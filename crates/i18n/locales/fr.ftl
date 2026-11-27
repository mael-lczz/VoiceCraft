app-name = CraftVoice
app-tagline = Dictée et notes de réunion, en local.

nav-home = Accueil
nav-meetings = Réunions
nav-history = Historique
nav-vocabulary = Vocabulaire
nav-settings = Réglages

common-ok = OK
common-cancel = Annuler
common-delete = Supprimer
common-confirm = Confirmer
common-copy = Copier
common-close = Fermer
common-save = Enregistrer
common-retry = Réessayer
common-loading = Chargement…
common-error-generic = Une erreur est survenue.

settings-tab-general = Général
settings-tab-dictation = Dictée
settings-tab-meetings = Réunions
settings-tab-prompts = Prompts
settings-tab-history = Historique
settings-tab-permissions = Autorisations

history-count =
    { $count ->
        [one] { $count } dictée
       *[other] { $count } dictées
    }

common-copied = Copié
common-edit = Modifier
datetime-format = %d/%m/%Y %H:%M
app-version = Version { $version }

placeholder-title = Pas encore disponible
placeholder-body = Cette section arrivera dans une prochaine mise à jour.
meetings-requested = La réunion { $id } a été demandée.

permission-mic-name = Microphone
permission-accessibility-name = Accessibilité
permission-granted = Autorisé
permission-denied = Refusé dans les Réglages Système
permission-not-asked = Pas encore demandé
permission-unknown = Vérification…
permission-allow = Autoriser
permission-open-settings = Ouvrir les Réglages Système

model-unknown = Vérification du modèle vocal…
model-missing = Le modèle vocal n'est pas encore téléchargé.
model-download = Télécharger
model-downloading = Téléchargement… { $done } sur { $total } Mo
model-verifying = Vérification du téléchargement…
model-loading = Chargement du modèle…
model-ready = Prêt. La reconnaissance vocale s'exécute sur ce Mac.
model-failed-offline = Pas de connexion internet. Connectez-vous et réessayez.
model-failed-disk-full = Espace disque insuffisant : { $needed } Mo nécessaires, { $available } Mo disponibles.
model-failed-corrupted = Le fichier téléchargé est endommagé. Téléchargez-le à nouveau.
model-failed-load = Le modèle n'a pas pu être chargé. Réessayez.
model-failed-other = Le téléchargement a échoué. Réessayez.

home-model = Modèle vocal
home-shortcut = Raccourci
home-mic-problem = L'accès au microphone manque, la dictée ne peut donc pas enregistrer.
home-accessibility-problem = L'accès à l'accessibilité manque, le texte ne peut donc pas être collé dans les autres apps.
home-recent = Dictées récentes
home-recent-empty = Aucune dictée pour l'instant.

history-search-hint = Rechercher dans les dictées
history-delete-all = Supprimer tout l'historique
history-select-all = Tout sélectionner
history-clear-selection = Désélectionner
history-load-more = Charger plus
history-empty = Aucune dictée dans l'historique.
history-empty-search = Aucune dictée ne correspond à cette recherche.
history-show-original = Afficher l'original
history-hide-original = Masquer l'original
history-select-row = Sélectionner la dictée du { $time }
history-showing = Affichage des { $count } plus récentes
history-selected =
    { $count ->
        [one] { $count } dictée sélectionnée
       *[other] { $count } dictées sélectionnées
    }
history-delete-selected = Supprimer la sélection ({ $count })
history-confirm-selected-title =
    { $count ->
        [one] Supprimer { $count } dictée ?
       *[other] Supprimer { $count } dictées ?
    }
history-confirm-selected-body = Cette action est irréversible.
history-confirm-all-title = Supprimer tout l'historique ?
history-confirm-all-body = Toutes les dictées seront supprimées définitivement. Cette action est irréversible.

vocab-intro = Mots et expressions remplacés dans vos dictées.
vocab-counter = { $count } / { $max }
vocab-phrase-hint = Expression
vocab-replacement-hint = Remplacement
vocab-add = Ajouter
vocab-empty = Aucune entrée pour l'instant.
vocab-error-full = Le vocabulaire est plein ({ $max } entrées maximum).
vocab-error-empty = L'expression ne peut pas être vide.
vocab-error-duplicate = Cette expression existe déjà.
vocab-confirm-delete-title = Supprimer « { $phrase } » ?
vocab-confirm-delete-body = Cette entrée sera retirée du vocabulaire.

onboarding-title = Configurer CraftVoice
onboarding-step-of = Étape { $current } sur { $total }
onboarding-step-permissions = Autorisations
onboarding-step-model = Modèle vocal
onboarding-step-try = Essayer
onboarding-back = Retour
onboarding-next = Suivant
onboarding-finish = Terminer
onboarding-mic-why = Nécessaire pour enregistrer votre voix.
onboarding-accessibility-why = Nécessaire pour coller le texte dans l'app que vous utilisez.
onboarding-permissions-warning = Des autorisations manquent. Vous pouvez continuer, mais la dictée ne fonctionnera pas complètement tant qu'elles ne sont pas accordées.
onboarding-model-intro = CraftVoice utilise Parakeet Ultra, qui s'exécute localement sur ce Mac. Votre voix n'en sort jamais.
onboarding-model-size = Taille du téléchargement : environ 632 Mo.
onboarding-try-intro = Cliquez dans la zone ci-dessous, appuyez sur le raccourci et parlez. Vos mots apparaissent dans la zone.
onboarding-try-hint = Votre dictée apparaît ici.

## Recording pill
pill-recording = À l'écoute
pill-transcribing = Transcription…
pill-pasted = Collé
pill-copied = Copié dans le presse-papiers
pill-copied-no-accessibility = Copié — autorisez l'accessibilité pour coller
pill-copied-app-changed = Copié — l'app active a changé
pill-cancelled = Annulé
pill-nothing-heard = Rien entendu
pill-error-microphone = Micro indisponible
pill-error-microphone-permission = Accès au micro nécessaire
pill-error-model-not-ready = Le modèle vocal n'est pas encore prêt
pill-error-transcription = La transcription a échoué
pill-error-generic = Un problème est survenu
pill-meeting = Réunion · { $time }
pill-meeting-hint = Ouvre la fenêtre de la réunion. L'enregistrement continue.

## Menu bar
menu-open = Ouvrir CraftVoice
menu-start-dictation = Démarrer la dictée
menu-stop-dictation = Arrêter la dictée
menu-start-meeting = Démarrer une réunion
menu-open-meeting = Ouvrir la réunion en cours
menu-quit = Quitter CraftVoice

## Meetings (services)
meeting-default-title = Réunion
meeting-speaker-me = Moi
meeting-speaker-them = Eux

## Prompt names
prompt-name-summary-default = Résumé par défaut
prompt-name-client-report = Compte rendu client
prompt-name-team-standup = Point d'équipe
prompt-name-interview = Entretien
prompt-name-merge-default = Fusion par défaut
prompt-name-ask-default = Réponse par défaut
