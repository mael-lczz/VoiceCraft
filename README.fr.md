# VoiceCraft

**Parlez au lieu de taper, et gardez des notes de vos réunions, le tout sur votre Mac.**

VoiceCraft est une application macOS pour les Mac à puce Apple. Maintenez une touche, parlez, et vos mots apparaissent dans l'application que vous utilisez. Lancez une réunion, et VoiceCraft écrit la transcription au fil de la conversation, puis la résume pour vous.

La reconnaissance vocale tourne **sur votre Mac**, sur le Neural Engine. Votre voix n'est jamais envoyée ailleurs. Pas de compte, aucune télémétrie.

*[Read in English](README.md)*

---

## Ce que fait VoiceCraft

### 🎙️ La dictée, partout
- Maintenez **⌥ droite** (la touche Option à droite de la barre d'espace), parlez, relâchez : le texte est collé dans l'application active (mail, notes, messagerie, éditeur de code…).
- Deux appuis rapides pour dicter sans tenir la touche, un appui pour arrêter. Le raccourci se change dans les réglages. **Échap** annule.
- Une petite pilule flottante montre que VoiceCraft écoute, avec un aperçu de vos mots en direct.
- Nettoyage léger en français et en anglais : les hésitations (« euh ») et les mots répétés par erreur sont retirés.
- Les nombres sont écrits en chiffres, des commandes vocales en anglais (« comma », « new line », « scratch that »), et votre propre vocabulaire pour les noms et le jargon.
- Mise au propre par une IA, en option, avec un ton adapté à chaque type d'application (e-mail, messagerie, notes, code).

### 🗓️ Les réunions
- Enregistre en même temps votre micro (« Moi ») et le son du Mac (« Eux ») : ça marche avec n'importe quelle application de visio.
- Transcription en direct, horodatée. Les autres participants sont distingués (« Personne 1 », « Personne 2 »…) et peuvent être renommés.
- Cliquez sur une ligne pour réécouter à partir de ce moment, corrigez une ligne, ou retranscrivez toute la réunion.
- Un résumé est rédigé à la fin : aperçu, points clés, décisions, actions. Le prompt est modifiable.
- Posez des questions sur une réunion ou sur toutes, avec des réponses citées.
- Marquez un moment important (**⌃⌥M**) : il est surligné et le résumé le reprend. Mettez une réunion en pause, et rangez vos réunions dans des dossiers.
- Vos propres notes à côté de la transcription. Export en PDF, ou copie en Markdown.
- Transcription de fichiers audio ou vidéo, par simple glisser-déposer.

### 🔒 Vos données restent à vous
- Tout est stocké sur votre Mac, dans `~/Library/Application Support/VoiceCraft/`.
- Les clés d'API des services d'IA sont rangées dans le trousseau de macOS.
- Durée de conservation réglable pour l'historique et l'audio des réunions. Suppression d'un élément ou de tout.
- Sauvegarde et restauration de toutes vos données en un seul fichier.
- Le réseau sert uniquement à télécharger le modèle vocal, à joindre le service d'IA que vous choisissez (si vous en choisissez un) et à vérifier les mises à jour.

### ✨ Et aussi
- Historique de vos dictées avec recherche, recherche globale avec **⌘K**.
- Thèmes clair et sombre, et taille de l'interface réglable (**⌘ +** / **⌘ −**).
- Interface en français et en anglais.
- Mises à jour signées et vérifiées avant installation, jamais pendant un enregistrement.

## Vos réunions dans Claude (MCP)

Dans **Réglages › IA et MCP**, autorisez les apps d'IA comme Claude à lire vos réunions (et, si vous le voulez, vos dictées) pour leur poser des questions, par exemple « résume mes cours de la semaine ». Désactivé par défaut, en lecture seule ; un bouton ajoute VoiceCraft à l'app Claude. Ce qu'une app lit part chez son fournisseur.

## Résumés par IA : à vous de choisir

La dictée et la transcription n'ont besoin d'aucun service d'IA. Les résumés, les questions et la mise au propre utilisent le service choisi dans **Réglages › IA et MCP** :

- **Ollama**, qui tourne sur votre Mac (rien ne quitte l'ordinateur), ou
- **Claude**, **ChatGPT** ou **Mistral**, avec votre propre clé d'API, ou
- tout autre service compatible avec l'API d'OpenAI (adresse, modèle et clé).

## Configuration requise

- Un Mac à puce Apple (M1 ou plus récent)
- macOS 14.2 ou plus récent
- Environ 1 Go d'espace libre pour le modèle vocal (632 Mo à télécharger)

## Installation

Téléchargez `VoiceCraft-<version>.zip` depuis la **[dernière version](https://github.com/mael-lczz/VoiceCraft/releases/latest)**, ouvrez-le, puis déplacez **VoiceCraft** dans le dossier **Applications**. Les versions suivantes s'installent toutes seules (Réglages › Général › Mises à jour).

Vous pouvez aussi construire l'application vous-même (voir [Construire l'application](#construire-lapplication)).

L'application n'est pas notarisée par Apple. La première fois que vous l'ouvrez sur un autre Mac, faites un clic droit dessus et choisissez **Ouvrir**.

### Premier lancement

Une courte configuration guidée :

1. Votre prénom (utilisé dans les réunions à la place de « Moi »).
2. Les autorisations macOS dont VoiceCraft a besoin.
3. Le téléchargement du modèle vocal (Parakeet Ultra), avec progression et reprise.
4. Une première dictée pour essayer.

### Autorisations macOS

| Autorisation | À quoi elle sert | Comment l'accorder |
| --- | --- | --- |
| Micro | Entendre votre voix | L'application la demande. |
| Accessibilité | Le raccourci de dictée, et le collage dans l'application active | Réglages Système › Confidentialité et sécurité › Accessibilité, activez VoiceCraft. |
| Enregistrement de l'audio système | Réunions : entendre les autres participants | Demandée à la première réunion, ou Réglages Système › Confidentialité et sécurité › Enregistrement de l'écran et de l'audio système › Enregistrement de l'audio système uniquement. |

Après avoir reconstruit l'application, macOS peut redemander l'Accessibilité. Lancer une fois `scripts/create-local-signing-identity.sh` évite ce souci (voir [RELEASING.md](RELEASING.md)).

## Construire l'application

VoiceCraft est écrit entièrement en Rust.

1. Installez Rust avec [rustup](https://rustup.rs). La bonne version est choisie automatiquement grâce à `rust-toolchain.toml`.
2. Construisez l'application :

   ```sh
   scripts/build-app.sh
   ```

   La première fois, le script télécharge la version prévue du framework de mise à jour Sparkle, puis compile la version finale et assemble une application signée dans `dist/VoiceCraft.app`.

Pour le développement :

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

Transcrire un fichier en ligne de commande (WAV mono 16 kHz) :

```sh
dist/VoiceCraft.app/Contents/MacOS/voicecraft --transcribe-file fichier.wav
```

## Documents du projet

| Document | Contenu |
| --- | --- |
| [CHANGELOG.md](CHANGELOG.md) | Les changements de chaque version (en anglais) |
| [FEATURES.md](FEATURES.md) | La liste complète des fonctionnalités et leur état |
| [ARCHITECTURE.md](ARCHITECTURE.md) | L'organisation du code (en anglais) |
| [DECISIONS.md](DECISIONS.md) | Les choix de conception et leurs raisons (en anglais) |
| [RELEASING.md](RELEASING.md) | Signer et publier une version (en anglais) |
| [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) | Les licences des composants et modèles utilisés |

## Licence

VoiceCraft est distribué sous la licence [PolyForm Noncommercial 1.0.0](LICENSE). Vous pouvez l'utiliser, l'étudier, le modifier et le partager pour tout usage **non commercial**. Un usage commercial n'est pas autorisé sans permission.

Les composants et modèles tiers gardent leurs propres licences : voir [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

© 2026 mael_lczz
