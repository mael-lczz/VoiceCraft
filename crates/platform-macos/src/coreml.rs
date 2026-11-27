//! Safe wrapper around Core ML: load a compiled model (`.mlmodelc`) and run predictions
//! with named multi-array inputs and outputs.

use std::ffi::c_void;
use std::path::Path;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::AnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_core_ml::{
    MLComputeUnits, MLDictionaryFeatureProvider, MLFeatureProvider, MLFeatureValue, MLModel,
    MLModelConfiguration, MLMultiArray, MLMultiArrayDataType,
};
use objc2_foundation::{NSArray, NSDictionary, NSError, NSInteger, NSNumber, NSString, NSURL};

/// Errors raised by Core ML.
#[derive(Debug, thiserror::Error)]
pub enum CoreMlError {
    #[error("model not found: {0}")]
    NotFound(String),
    #[error("could not load model: {0}")]
    Load(String),
    #[error("prediction failed: {0}")]
    Predict(String),
    #[error("missing output `{0}`")]
    MissingOutput(String),
    #[error("tensor `{name}`: {reason}")]
    Tensor { name: String, reason: String },
}

/// Hardware used to run a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputeUnits {
    CpuOnly,
    CpuAndGpu,
    CpuAndNeuralEngine,
    All,
}

impl ComputeUnits {
    fn raw(self) -> MLComputeUnits {
        match self {
            Self::CpuOnly => MLComputeUnits::CPUOnly,
            Self::CpuAndGpu => MLComputeUnits::CPUAndGPU,
            Self::CpuAndNeuralEngine => MLComputeUnits::CPUAndNeuralEngine,
            Self::All => MLComputeUnits::All,
        }
    }
}

/// Borrowed input data for one named tensor.
#[derive(Debug, Clone, Copy)]
pub enum TensorIn<'a> {
    F32 { shape: &'a [usize], data: &'a [f32] },
    I32 { shape: &'a [usize], data: &'a [i32] },
}

impl TensorIn<'_> {
    fn shape(&self) -> &[usize] {
        match self {
            Self::F32 { shape, .. } | Self::I32 { shape, .. } => shape,
        }
    }
    fn len(&self) -> usize {
        match self {
            Self::F32 { data, .. } => data.len(),
            Self::I32 { data, .. } => data.len(),
        }
    }
}

/// A loaded Core ML model.
#[derive(Debug)]
pub struct MlModel {
    inner: Retained<MLModel>,
}

// SAFETY: Apple documents `MLModel` prediction methods as thread-safe; the wrapper never
// exposes interior mutable state.
unsafe impl Send for MlModel {}
// SAFETY: see above.
unsafe impl Sync for MlModel {}

fn ns_error(err: &NSError) -> String {
    err.localizedDescription().to_string()
}

impl MlModel {
    /// Loads a compiled `.mlmodelc` directory.
    pub fn load(path: &Path, units: ComputeUnits) -> Result<Self, CoreMlError> {
        if !path.exists() {
            return Err(CoreMlError::NotFound(path.display().to_string()));
        }
        let path_str = path
            .to_str()
            .ok_or_else(|| CoreMlError::NotFound(path.display().to_string()))?;
        autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(path_str), true);
            // SAFETY: plain Objective-C object creation and configuration.
            let config = unsafe { MLModelConfiguration::new() };
            // SAFETY: setter on an owned configuration object.
            unsafe { config.setComputeUnits(units.raw()) };
            // SAFETY: valid URL and configuration; errors are returned, not thrown.
            let model =
                unsafe { MLModel::modelWithContentsOfURL_configuration_error(&url, &config) }
                    .map_err(|e| CoreMlError::Load(ns_error(&e)))?;
            Ok(Self { inner: model })
        })
    }

    /// Runs one prediction.
    pub fn predict(&self, inputs: &[(&str, TensorIn<'_>)]) -> Result<Outputs, CoreMlError> {
        autoreleasepool(|_| {
            let mut keys: Vec<Retained<NSString>> = Vec::with_capacity(inputs.len());
            let mut values: Vec<Retained<AnyObject>> = Vec::with_capacity(inputs.len());
            for (name, tensor) in inputs {
                let array = make_array(name, *tensor)?;
                // SAFETY: wraps a valid multi-array.
                let value = unsafe { MLFeatureValue::featureValueWithMultiArray(&array) };
                keys.push(NSString::from_str(name));
                values.push(Retained::into_super(Retained::into_super(value)));
            }
            let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
            let dict = NSDictionary::from_retained_objects(&key_refs, &values);
            // SAFETY: dictionary of NSString → MLFeatureValue, as Core ML expects.
            let provider = unsafe {
                MLDictionaryFeatureProvider::initWithDictionary_error(
                    MLDictionaryFeatureProvider::alloc(),
                    &dict,
                )
            }
            .map_err(|e| CoreMlError::Predict(ns_error(&e)))?;
            let provider = ProtocolObject::from_ref(&*provider);
            // SAFETY: valid provider; errors are returned, not thrown.
            let out = unsafe { self.inner.predictionFromFeatures_error(provider) }
                .map_err(|e| CoreMlError::Predict(ns_error(&e)))?;
            Ok(Outputs { inner: out })
        })
    }
}

fn shape_array(shape: &[usize]) -> Retained<NSArray<NSNumber>> {
    let numbers: Vec<Retained<NSNumber>> = shape
        .iter()
        .map(|&d| NSNumber::new_isize(isize::try_from(d).unwrap_or(isize::MAX)))
        .collect();
    NSArray::from_retained_slice(&numbers)
}

fn read_isizes(array: &NSArray<NSNumber>) -> Vec<isize> {
    array.iter().map(|n| n.as_isize()).collect()
}

fn make_array(name: &str, tensor: TensorIn<'_>) -> Result<Retained<MLMultiArray>, CoreMlError> {
    let shape = tensor.shape();
    let expected: usize = shape.iter().product();
    if expected != tensor.len() {
        return Err(CoreMlError::Tensor {
            name: name.to_owned(),
            reason: format!(
                "shape {shape:?} needs {expected} values, got {}",
                tensor.len()
            ),
        });
    }
    let dtype = match tensor {
        TensorIn::F32 { .. } => MLMultiArrayDataType::Float32,
        TensorIn::I32 { .. } => MLMultiArrayDataType::Int32,
    };
    // SAFETY: shape and data type are valid; contents are written below before use.
    let array = unsafe {
        MLMultiArray::initWithShape_dataType_error(
            MLMultiArray::alloc(),
            &shape_array(shape),
            dtype,
        )
    }
    .map_err(|e| CoreMlError::Tensor {
        name: name.to_owned(),
        reason: ns_error(&e),
    })?;
    // SAFETY: getter on a valid array.
    let strides = read_isizes(&*unsafe { array.strides() });
    let shape_i: Vec<isize> = shape.iter().map(|&d| d as isize).collect();
    let block = RcBlock::new(
        move |ptr: NonNull<c_void>, _size: NSInteger, _strides: NonNull<NSArray<NSNumber>>| {
            match tensor {
                TensorIn::F32 { data, .. } => {
                    // SAFETY: Core ML hands us a buffer for this Float32 array, laid out with
                    // `strides`; every computed offset is inside the allocation.
                    unsafe { scatter(ptr.cast::<f32>(), &shape_i, &strides, data) }
                }
                TensorIn::I32 { data, .. } => {
                    // SAFETY: as above, for Int32.
                    unsafe { scatter(ptr.cast::<i32>(), &shape_i, &strides, data) }
                }
            }
        },
    );
    // SAFETY: the handler runs synchronously and only writes inside the buffer.
    unsafe { array.getMutableBytesWithHandler(&block) };
    Ok(array)
}

/// Writes contiguous `data` into a strided buffer.
///
/// # Safety
/// `dst` must point to a buffer large enough for `shape` laid out with `strides`.
unsafe fn scatter<T: Copy>(dst: NonNull<T>, shape: &[isize], strides: &[isize], data: &[T]) {
    for_each_index(shape, |flat, idx| {
        let off: isize = idx.iter().zip(strides).map(|(i, s)| i * s).sum();
        // SAFETY: guaranteed by the caller.
        unsafe { dst.as_ptr().offset(off).write(data[flat]) };
    });
}

/// Visits every multi-index of `shape` in row-major order.
fn for_each_index(shape: &[isize], mut f: impl FnMut(usize, &[isize])) {
    let total: isize = shape.iter().product();
    if total <= 0 {
        return;
    }
    let mut idx = vec![0isize; shape.len()];
    for flat in 0..total as usize {
        f(flat, &idx);
        for d in (0..shape.len()).rev() {
            idx[d] += 1;
            if idx[d] < shape[d] {
                break;
            }
            idx[d] = 0;
        }
    }
}

/// Outputs of one prediction.
pub struct Outputs {
    inner: Retained<ProtocolObject<dyn MLFeatureProvider>>,
}

impl std::fmt::Debug for Outputs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Outputs")
    }
}

/// A contiguous (row-major) output tensor.
#[derive(Debug, Clone, PartialEq)]
pub struct Tensor<T> {
    pub shape: Vec<usize>,
    pub data: Vec<T>,
}

impl Outputs {
    fn array(&self, name: &str) -> Result<Retained<MLMultiArray>, CoreMlError> {
        // SAFETY: lookup on a valid provider.
        let value = unsafe { self.inner.featureValueForName(&NSString::from_str(name)) }
            .ok_or_else(|| CoreMlError::MissingOutput(name.to_owned()))?;
        // SAFETY: getter on a valid feature value.
        unsafe { value.multiArrayValue() }.ok_or_else(|| CoreMlError::Tensor {
            name: name.to_owned(),
            reason: "not a multi-array".to_owned(),
        })
    }

    /// Reads a float output (Float32, Float16 or Double) as `f32`.
    pub fn f32(&self, name: &str) -> Result<Tensor<f32>, CoreMlError> {
        let array = self.array(name)?;
        // SAFETY: getters on a valid array.
        let (shape, strides, dtype) = unsafe {
            (
                read_isizes(&array.shape()),
                read_isizes(&array.strides()),
                array.dataType(),
            )
        };
        let out = std::cell::RefCell::new(Vec::new());
        let block = RcBlock::new(|ptr: NonNull<c_void>, _size: NSInteger| {
            // SAFETY: buffer laid out with `strides` for the reported data type.
            *out.borrow_mut() = unsafe {
                if dtype == MLMultiArrayDataType::Float32 {
                    gather(ptr.cast::<f32>(), &shape, &strides, |v| v)
                } else if dtype == MLMultiArrayDataType::Float16 {
                    gather(ptr.cast::<u16>(), &shape, &strides, |v| {
                        half::f16::from_bits(v).to_f32()
                    })
                } else if dtype == MLMultiArrayDataType::Double {
                    gather(ptr.cast::<f64>(), &shape, &strides, |v| v as f32)
                } else {
                    Vec::new()
                }
            };
        });
        // SAFETY: the handler runs synchronously and only reads inside the buffer.
        unsafe { array.getBytesWithHandler(&block) };
        drop(block);
        finish(name, shape, out.into_inner())
    }

    /// Reads an Int32 output.
    pub fn i32(&self, name: &str) -> Result<Tensor<i32>, CoreMlError> {
        let array = self.array(name)?;
        // SAFETY: getters on a valid array.
        let (shape, strides, dtype) = unsafe {
            (
                read_isizes(&array.shape()),
                read_isizes(&array.strides()),
                array.dataType(),
            )
        };
        if dtype != MLMultiArrayDataType::Int32 {
            return Err(CoreMlError::Tensor {
                name: name.to_owned(),
                reason: "not Int32".into(),
            });
        }
        let out = std::cell::RefCell::new(Vec::new());
        let block = RcBlock::new(|ptr: NonNull<c_void>, _size: NSInteger| {
            // SAFETY: Int32 buffer laid out with `strides`.
            *out.borrow_mut() = unsafe { gather(ptr.cast::<i32>(), &shape, &strides, |v| v) };
        });
        // SAFETY: the handler runs synchronously and only reads inside the buffer.
        unsafe { array.getBytesWithHandler(&block) };
        drop(block);
        finish(name, shape, out.into_inner())
    }
}

fn finish<T>(name: &str, shape: Vec<isize>, data: Vec<T>) -> Result<Tensor<T>, CoreMlError> {
    let shape: Vec<usize> = shape.into_iter().map(|d| d.max(0) as usize).collect();
    if data.len() != shape.iter().product::<usize>() {
        return Err(CoreMlError::Tensor {
            name: name.to_owned(),
            reason: "unsupported data type".into(),
        });
    }
    Ok(Tensor { shape, data })
}

/// Copies a strided buffer into a contiguous vector.
///
/// # Safety
/// `src` must point to a buffer laid out with `strides` covering `shape`.
unsafe fn gather<S: Copy, T>(
    src: NonNull<S>,
    shape: &[isize],
    strides: &[isize],
    conv: impl Fn(S) -> T,
) -> Vec<T> {
    let total: isize = shape.iter().product();
    let mut out = Vec::with_capacity(total.max(0) as usize);
    for_each_index(shape, |_, idx| {
        let off: isize = idx.iter().zip(strides).map(|(i, s)| i * s).sum();
        // SAFETY: guaranteed by the caller.
        out.push(conv(unsafe { src.as_ptr().offset(off).read() }));
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_major_indices() {
        let mut seen = Vec::new();
        for_each_index(&[2, 3], |flat, idx| seen.push((flat, idx.to_vec())));
        assert_eq!(seen.len(), 6);
        assert_eq!(seen[4], (4, vec![1, 1]));
    }

    #[test]
    fn strided_round_trip() {
        // 2x3 logical array stored with a padded row stride of 4.
        let mut buf = vec![0f32; 8];
        let data = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let ptr = NonNull::new(buf.as_mut_ptr()).expect("non-null");
        // SAFETY: buffer has room for 2 rows of stride 4.
        unsafe { scatter(ptr, &[2, 3], &[4, 1], &data) };
        assert_eq!(buf, vec![1.0, 2.0, 3.0, 0.0, 4.0, 5.0, 6.0, 0.0]);
        // SAFETY: same buffer and layout.
        let back = unsafe { gather(ptr, &[2, 3], &[4, 1], |v| v) };
        assert_eq!(back, data);
    }
}
