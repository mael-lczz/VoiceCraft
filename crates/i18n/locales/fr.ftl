app-name = VoiceCraft
app-tagline = Dictée et notes de réunion, en local.

search-open = Rechercher
search-hint = Rechercher dans les dictées, réunions et chats…
search-intro = Tapez au moins deux lettres. Tout est cherché sur ce Mac : dictées, titres, résumés, notes, transcriptions et chats.
search-none = Aucun résultat.
search-keys = ↑ ↓ pour choisir · Entrée pour ouvrir · Échap pour fermer
search-kind-dictation = Dictée
search-kind-meeting = Réunion
search-kind-summary = Résumé
search-kind-notes = Notes
search-kind-transcript = Transcription
search-kind-chat = Chat
search-kind-all-chat = Chat (toutes les réunions)
nav-home = Accueil
nav-meetings = Réunions
nav-files = Fichiers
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
settings-tab-transcription = Transcription
settings-tab-meetings = Réunions
settings-tab-prompts = Prompts
settings-tab-data = Mes données
settings-tab-permissions = Autorisations
settings-tab-ai = IA et MCP
mcp-intro = Les apps d'IA qui parlent le protocole MCP (Claude, ChatGPT, certains éditeurs) peuvent lire vos réunions quand vous le leur demandez, par exemple : « Résume mes cours de chimie de la semaine ».
mcp-enabled = Autoriser les apps d'IA à lire VoiceCraft
mcp-enabled-hint = Titres, résumés, notes et transcriptions des réunions. VoiceCraft ne fait que lire : rien n'est modifié, et ni l'audio ni vos chats avec l'IA ne sont partagés. Ce qu'une app lit part chez son fournisseur (Anthropic pour Claude, OpenAI pour ChatGPT…).
mcp-share-dictations = Partager aussi l'historique des dictées
mcp-share-dictations-hint = Le texte de vos dictées récentes. Désactivé, elles n'apparaissent jamais, même dans une recherche.
mcp-last-access = Dernière lecture par une app d'IA : { $date }
mcp-never-accessed = Aucune app d'IA n'a encore lu VoiceCraft.
mcp-connect = Connecter une app
mcp-claude-title = Claude (application pour Mac)
mcp-claude-missing = Claude n'est pas installé sur ce Mac.
mcp-claude-not-added = VoiceCraft n'est pas encore ajouté à Claude.
mcp-claude-added = VoiceCraft est ajouté à Claude. Il ne lit rien tant que l'accès ci-dessus est désactivé.
mcp-claude-add = Ajouter à Claude
mcp-claude-remove = Retirer de Claude
mcp-claude-done = Ajouté. Quittez et rouvrez Claude pour qu'il voie VoiceCraft.
mcp-claude-removed = Retiré. Quittez et rouvrez Claude.
mcp-claude-failed = Le fichier de réglages de Claude n'a pas pu être modifié (il est peut-être abîmé). Rien n'a été changé.
mcp-other-title = Autres apps
mcp-other-help = Pour Claude Code, copiez la commande et collez-la dans un terminal. Pour une autre app, copiez la configuration et ajoutez-la à ses serveurs MCP.
mcp-copy-command = Copier la commande Claude Code
mcp-copy-config = Copier la configuration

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
history-export-json = Exporter en JSON
history-export-markdown = Exporter en Markdown
history-export-title = Historique des dictées
history-export-panel = Exporter l’historique
history-export-done = Historique exporté.
history-export-failed = L’historique n’a pas pu être exporté.
history-select-all = Tout sélectionner
history-clear-selection = Désélectionner
history-retry = Réessayer
history-not-transcribed = Non transcrit : l’audio est gardé 7 jours, vous pouvez réessayer.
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

onboarding-title = Configurer VoiceCraft
onboarding-step-of = Étape { $current } sur { $total }
onboarding-step-name = Bienvenue
title-onboarding-name = Bienvenue, *on fait connaissance ?*
onboarding-name-intro = Comment vous appelez-vous ? Votre prénom remplace « Moi » dans les réunions et aide l’IA à savoir qui parle dans les résumés.
onboarding-name-note = Facultatif. Il reste sur ce Mac et se modifie dans Réglages › Général.
settings-smart-dictation = Dictée intelligente
settings-live-preview = Aperçu en direct dans la pilule
settings-live-preview-hint = Les mots reconnus s’affichent au-dessus de la pilule pendant que vous parlez. Le texte final, collé à la fin, peut être un peu différent.
settings-numbers-to-digits = Écrire les nombres en chiffres
settings-numbers-to-digits-hint = « vingt-cinq pour cent » devient « 25 % » (français et anglais).
settings-ai-cleanup = Mettre au propre avec l’IA
settings-ai-cleanup-hint = Après chaque dictée, l’IA relit le texte avant qu’il soit collé : elle retire les « euh » et les répétitions, corrige la ponctuation et adapte le ton à l’app.
settings-ai-cleanup-how-title = Comment ça marche
settings-ai-cleanup-how = 1. Vous dictez : le texte est d’abord transcrit sur votre Mac, comme d’habitude.
    2. Ce texte est envoyé à { $provider } (le fournisseur choisi plus haut), avec le ton prévu pour l’app où vous écrivez.
    3. La version corrigée est collée. Cela ajoute en général une à trois secondes.
    Si l’IA ne répond pas dans les 8 secondes, ou si sa réponse change trop le texte, c’est votre texte d’origine qui est collé.
    Avec un service en ligne (Claude, ChatGPT, Mistral), le texte dicté quitte votre Mac ; avec Ollama, tout reste en local.
settings-apps-email-list = Mail, Outlook, Spark, Superhuman, Airmail, Mimestream. Gmail dans le navigateur compte comme « autres apps ».
settings-apps-chat-list = Messages, Slack, WhatsApp, Discord, Teams, Telegram, Signal, Messenger, Skype.
settings-apps-notes-list = Notes, Pages, Word, Notion, Obsidian, Bear, Drafts, Ulysses, Craft, TextEdit.
settings-apps-code-list = VS Code, Cursor, Zed, Xcode, JetBrains, Sublime Text, Terminal, iTerm, Warp, Ghostty, Claude.
settings-apps-other-list = Toutes les autres, y compris les navigateurs (Safari, Chrome, Arc…) et les sites web.
settings-lower-volume = Baisser le son du Mac pendant la dictée
settings-lower-volume-hint = Le son descend tant que vous parlez, puis revient à son niveau. Jamais pendant une réunion, pour continuer à entendre les participants.
settings-style-natural = Naturel
settings-style-formal = Soutenu
settings-style-casual = Décontracté
settings-apps-email = Ton dans les e-mails
settings-apps-chat = Ton dans les messageries
settings-apps-notes = Ton dans les notes et documents
settings-apps-code = Ton dans le code et le terminal
settings-apps-other = Ton dans les autres apps
settings-press-enter = Appuyer sur Entrée après le collage
settings-press-enter-never = Jamais
settings-press-enter-chat = Dans les messageries (envoie le message)
settings-press-enter-always = Toujours
settings-open-at-login = Ouvrir VoiceCraft au démarrage du Mac
settings-open-at-login-failed = macOS n’a pas accepté le changement. Réessayez depuis l’app installée dans Applications.
settings-open-at-login-approve = À valider dans Réglages Système › Général › Ouverture.
settings-transcription-intro = Le modèle qui transforme votre voix en texte, pour la dictée comme pour les réunions. Tous fonctionnent sur votre Mac, sans internet, et sont open source.
settings-transcription-more = D’autres modèles open source pourront s’ajouter ici. Un modèle se télécharge en arrière-plan : celui en service continue de fonctionner.
model-ultra-name = Parakeet Ultra
model-ultra-by = Moondream, d’après NVIDIA Parakeet TDT 0.6B v3 · conversion Core ML FluidInference
model-ultra-about = La meilleure précision : réentraîné pour faire moins d’erreurs que l’original dans toutes ses langues.
model-v3-name = Parakeet TDT 0.6B v3
model-v3-by = NVIDIA · conversion Core ML FluidInference
model-v3-about = Le modèle d’origine de NVIDIA. Un peu moins précis, mais plus léger à télécharger et à garder sur le disque.
model-languages-25 = 25 langues européennes, dont le français et l’anglais
model-facts = { $languages } · { $size } Mo
model-licence = Licence CC BY 4.0 et fiche du modèle
model-tag-active = En service
model-tag-installed = Téléchargé
model-tag-recommended = Recommandé
model-install = Installer
model-uninstall = Désinstaller
model-uninstall-title = Désinstaller { $name } ?
model-uninstall-body = Le modèle est supprimé de ce Mac. Vous pourrez le réinstaller à tout moment (nouveau téléchargement).
model-uninstall-switch-body = C’est le modèle en service : VoiceCraft passe d’abord à l’autre modèle installé, puis supprime celui-ci. Vous pourrez le réinstaller à tout moment.
model-uninstall-last-body = C’est le seul modèle installé : sans lui, la dictée et les réunions ne fonctionnent plus jusqu’à ce que vous en installiez un.
model-use = Utiliser ce modèle
model-downloading-mb = { $done } sur { $total } Mo
model-use-later = Disponible après la dictée, la réunion ou la transcription en cours.
settings-backup = Sauvegarde
settings-backup-intro = Enregistrez tout dans un seul fichier pour le garder en sécurité ou changer de Mac.
settings-backup-included = Inclus : réunions, historique, vocabulaire, consignes, conversations et réglages.
settings-backup-excluded = Non inclus : modèles de transcription (retéléchargés sur le nouveau Mac), audio des dictées non transcrites, audio des réunions et clés d’API (elles restent dans le Trousseau du Mac, saisissez-les de nouveau).
settings-backup-save = Enregistrer une sauvegarde…
settings-backup-restore = Restaurer une sauvegarde…
settings-backup-save-panel = Enregistrer une sauvegarde VoiceCraft
settings-backup-restore-panel = Choisir une sauvegarde VoiceCraft
settings-backup-done = Sauvegarde enregistrée.
settings-backup-failed = La sauvegarde n’a pas pu être enregistrée.
settings-backup-invalid = Ce fichier n’est pas une sauvegarde VoiceCraft valide.
settings-backup-newer = Cette sauvegarde vient d’une version plus récente de VoiceCraft. Mettez d’abord l’app à jour.
settings-backup-restore-failed = La sauvegarde n’a pas pu être restaurée. Vos données n’ont pas été modifiées.
settings-backup-confirm-title = Restaurer cette sauvegarde ?
settings-backup-confirm-body = Tout le contenu de VoiceCraft ({ $meetings } réunions, { $history } dictées) sera remplacé par la sauvegarde faite le { $date }. Une copie de sécurité des données actuelles est gardée dans le dossier des copies de sécurité, puis VoiceCraft redémarre.
settings-backup-confirm-yes = Restaurer et redémarrer
settings-data-intro = Tout ce que VoiceCraft garde sur ce Mac, et ce que vous pouvez en faire : le récupérer, le sauvegarder, le supprimer. Rien n’est envoyé ailleurs, sauf le texte transmis au fournisseur d’IA que vous avez choisi.
settings-data-history = Historique des dictées
settings-data-stats = Statistiques
settings-deleted-stats = Statistiques des éléments supprimés
settings-deleted-stats-hint = Quand vous supprimez des dictées ou des réunions. Le nettoyage automatique de l’historique garde les statistiques, sauf avec « Toujours les effacer ».
settings-deleted-stats-ask = Demander à chaque fois
settings-deleted-stats-keep = Toujours les garder
settings-deleted-stats-erase = Toujours les effacer
settings-reset-stats = Réinitialiser mes statistiques
settings-reset-stats-title = Réinitialiser vos statistiques ?
settings-reset-stats-body = Les compteurs repartent de zéro à partir de maintenant. Vos dictées et vos réunions ne sont pas touchées.
settings-reset-stats-confirm = Réinitialiser
settings-reset-stats-done = Statistiques réinitialisées.
delete-stats-keep = Garder les statistiques
delete-stats-keep-hint = Les mots, les durées et les apps restent comptés. Le texte, lui, est effacé.
delete-stats-remember = Ne plus demander
delete-stats-remember-hint = Modifiable dans Réglages › Mes données.
delete-stats-kept-note = Les statistiques seront gardées (Réglages › Mes données).
delete-stats-erased-note = Les statistiques seront effacées aussi (Réglages › Mes données).
settings-folders = Dossiers de l’app
settings-folder-open = Ouvrir
settings-folder-data = Données
settings-folder-data-hint = Réunions, historique, réglages : tout ce que VoiceCraft garde sur ce Mac.
settings-folder-models = Modèles de transcription
settings-folder-models-hint = Les modèles Parakeet téléchargés (plusieurs centaines de Mo chacun).
settings-folder-models-open = Ouvrir le dossier des modèles
settings-folder-backups = Copies de sécurité
settings-folder-backups-hint = Copies automatiques de la base, faites avant chaque mise à jour de ses données.
settings-folder-failed = Dictées non transcrites
settings-folder-failed-hint = L’audio gardé 7 jours pour pouvoir réessayer depuis l’Historique.
settings-user-name = Prénom
settings-user-name-hint = Votre prénom
settings-user-name-help = Remplace « Moi » dans les réunions et indique à l’IA qui vous êtes.
onboarding-step-permissions = Autorisations
onboarding-step-model = Modèle vocal
onboarding-step-try = Essayer
onboarding-back = Retour
onboarding-next = Suivant
onboarding-finish = Terminer
onboarding-mic-why = Nécessaire pour enregistrer votre voix.
onboarding-accessibility-why = Nécessaire pour coller le texte dans l'app que vous utilisez.
onboarding-permissions-warning = Des autorisations manquent. Vous pouvez continuer, mais la dictée ne fonctionnera pas complètement tant qu'elles ne sont pas accordées.
onboarding-model-intro = VoiceCraft utilise Parakeet Ultra, qui s'exécute localement sur ce Mac. Votre voix n'en sort jamais.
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
pill-nothing-heard = Rien entendu… rapprochez-vous un peu
pill-error-microphone = Micro indisponible
pill-error-microphone-permission = Accès au micro nécessaire
pill-error-model-not-ready = Le modèle vocal n'est pas encore prêt
pill-error-transcription = La transcription a échoué
pill-error-generic = Un problème est survenu
pill-call-detected = Appel détecté
pill-call-detected-app = Appel { $app } détecté
pill-call-record = Enregistrer
settings-detect-calls = Proposer d’enregistrer quand un appel commence
settings-identify-speakers = Distinguer les voix
settings-identify-speakers-hint = Sépare les voix en « Personne 1 », « Personne 2 »… que vous pouvez renommer : celles des appels, et celles que le micro entend (cours, réunion en salle). Les voix sont regroupées une dernière fois à la fin de la réunion. Tout se passe sur ce Mac ; un petit modèle de voix (15 Mo) est téléchargé au premier démarrage d’une réunion.
settings-detect-calls-hint = Quand une app d’appel (Zoom, Teams, Meet dans le navigateur…) utilise le micro, la pilule propose d’enregistrer. Rien ne démarre sans votre clic.
pill-meeting = Réunion · { $time }
pill-meeting-hint = Ouvre la fenêtre de la réunion. L'enregistrement continue.
pill-meeting-paused = Réunion en pause · { $time }
pill-meeting-paused-hint = Ouvre la fenêtre de la réunion, pour la reprendre.
pill-paused-sleep = Réunion mise en pause pendant la veille
pill-paused-reminder = Réunion en pause depuis { $hours } h
pill-resume = Reprendre

## Menu bar
menu-open = Ouvrir VoiceCraft
menu-start-dictation = Démarrer la dictée
menu-stop-dictation = Arrêter la dictée
menu-start-meeting = Démarrer une réunion
menu-open-meeting = Ouvrir la réunion en cours
menu-pause-meeting = Mettre la réunion en pause
menu-resume-meeting = Reprendre la réunion
menu-recent = Dernières dictées (clic pour copier)
menu-quit = Quitter VoiceCraft

## Meetings (services)
meeting-title-format = %d/%m/%Y à %H:%M
meeting-default-title = Réunion
meeting-speaker-me = Moi
meeting-speaker-file = Enregistrement
meeting-speaker-them = Eux
meeting-speaker-person = Personne { $number }
meeting-speakers-title = Intervenants
meeting-speaker-rename = Renommer
meeting-speaker-name-hint = Nom
meeting-speaker-save = Enregistrer

## Prompt names
prompt-name-summary-default = Résumé par défaut
prompt-name-client-report = Compte rendu client
prompt-name-team-standup = Point d'équipe
prompt-name-interview = Entretien
prompt-name-merge-default = Fusion par défaut
prompt-name-ask-default = Réponse par défaut

## Shared formats and AI errors
date-format = %d/%m/%Y
time-format = %H:%M
ai-error-offline = Impossible de joindre le fournisseur d’IA — vérifiez Réglages › IA et MCP.
ai-error-auth = Clé d’API refusée : vérifiez-la ou enregistrez-en une nouvelle.
ai-error-model-not-found = Le fournisseur d’IA ne connaît pas ce modèle — vérifiez Réglages › IA et MCP.
ai-error-rate-limited = Le fournisseur d’IA limite les requêtes. Réessayez dans un instant.
ai-error-other = La requête à l’IA a échoué. Réessayez.

## Language names
lang-name-fr = Français
lang-name-en = Anglais
lang-name-de = Allemand
lang-name-es = Espagnol
lang-name-it = Italien
lang-name-nl = Néerlandais
lang-name-pt = Portugais

## Meetings list
meetings-file-choose = Choisissez un fichier audio ou vidéo à transcrire
meetings-file-running = Transcription de « { $name } » : { $percent } %
meetings-file-failed = Impossible de lire « { $name } ». Essayez un autre format (mp3, m4a, wav, mp4, mov).
meetings-file-stop = Arrêter
meetings-ask-all = Interroger toutes les réunions
title-ask-all = Toutes vos *réunions*
meetings-ask-all-empty-body = Posez une question sur l’ensemble de vos réunions : l’IA lit celles qui en parlent le plus et cite leur titre et leur date.
meetings-ask-all-clear-body = Les questions et les réponses sur l’ensemble des réunions seront supprimées définitivement. Les réunions elles-mêmes sont conservées.
meetings-ask-all-hint = Posez une question sur toutes vos réunions…
title-files = Transcrire un *fichier*
files-intro = Un enregistrement audio ou vidéo devient une réunion, transcrite sur votre Mac.
files-drop = Glissez un fichier audio ou vidéo ici
files-drop-or = ou
files-model-needed = Le modèle vocal doit d’abord être téléchargé (voir l’Accueil).
files-choose = Choisir un fichier
files-done = « { $name } » est transcrit.
files-open = Ouvrir la réunion
files-formats-title = Fichiers compatibles
files-formats-audio-label = Audio
files-formats-audio = MP3, M4A, WAV, AIFF, CAF, AAC, FLAC
files-formats-video-label = Vidéo
files-formats-video = MP4, MOV, M4V, 3GP (seul le son est utilisé)
files-formats-length-label = Durée
files-formats-length = Pas de limite. La transcription va bien plus vite que la durée du fichier ; vous pouvez continuer à utiliser votre Mac.
files-formats-result-label = Résultat
files-formats-result = Une nouvelle réunion, avec résumé et chat. Les voix ne sont pas séparées : tout apparaît sous « Enregistrement ».
meetings-start = Démarrer une réunion
meetings-open = Ouvrir
meetings-open-live = Ouvrir
meetings-recording = Enregistrement · { $time }
meetings-paused = En pause · { $time }
meetings-search-hint = Rechercher dans les réunions
meetings-empty = Aucune réunion pour l’instant.
meetings-empty-search = Aucune réunion ne correspond à cette recherche.
meetings-count =
    { $count ->
        [one] { $count } réunion
       *[other] { $count } réunions
    }
meetings-selected =
    { $count ->
        [one] { $count } réunion sélectionnée
       *[other] { $count } réunions sélectionnées
    }
meetings-select-row = Sélectionner la réunion « { $title } »
meetings-day-today = Aujourd’hui
meetings-day-yesterday = Hier
meetings-status-recording = Enregistrement
meetings-status-transcribing = Transcription
meetings-status-done = Terminée
meetings-status-failed = Échec
meetings-merged-marker = Fusionnée
meetings-merge-parts =
    { $count ->
        [one] { $count } partie
       *[other] { $count } parties
    }
meetings-delete-selected = Supprimer ({ $count })
meetings-merge-selected = Fusionner ({ $count })
meetings-folder-all = Toutes
meetings-folder-new = Dossier
meetings-folder-new-ellipsis = Nouveau dossier…
meetings-folder-new-title = Nouveau dossier
meetings-folder-rename = Renommer le dossier
meetings-folder-rename-title = Renommer le dossier
meetings-folder-name-hint = Nom du dossier (une matière, un client, un projet…)
meetings-folder-create = Créer
meetings-folder-delete = Supprimer le dossier
meetings-folder-delete-title = Supprimer le dossier « { $name } » ?
meetings-folder-delete-body = Les réunions qu’il contient sont gardées : elles n’ont simplement plus de dossier.
meetings-folder-move = Ranger dans… ({ $count })
meetings-folder-none = Sans dossier
meetings-folder-label = Dossier
meetings-folder-empty = Aucune réunion dans ce dossier. Sélectionnez des réunions dans « Toutes », puis « Ranger dans… ».
meetings-live-excluded = La réunion en cours d’enregistrement n’est pas incluse.
meetings-confirm-delete-title =
    { $count ->
        [one] Supprimer { $count } réunion ?
       *[other] Supprimer { $count } réunions ?
    }
meetings-confirm-delete-body = Leurs transcriptions et leurs résumés seront supprimés définitivement. Cette action est irréversible.

## Merge dialog
meetings-merge-title =
    { $count ->
        [one] Fusionner { $count } *réunion*
       *[other] Fusionner { $count } *réunions*
    }
meetings-merge-keeps-originals = Les réunions d’origine sont conservées.
meetings-merge-name = Titre
meetings-merged-default-title = Réunion fusionnée { $date }
meetings-merge-prompt = Prompt
meetings-merge-prompt-note = Les prompts se modifient dans Réglages › Prompts.
meetings-merge-confirm = Fusionner
meetings-merge-running = Fusion en cours…
meetings-merge-cancel-ai = Annuler la fusion

## Meeting detail
meetings-back = Retour
meetings-title-hint = Titre de la réunion
meetings-not-found = Cette réunion n’existe plus.
meetings-my-notes = Mes notes
meetings-notes-hint = Vos propres notes pour cette réunion
meetings-summary = Résumé
meetings-summary-prompt = Prompt du résumé
meetings-summary-generate = Générer
meetings-summary-regenerate = Régénérer
meetings-summary-cancel = Annuler
meetings-summary-running = Rédaction du résumé…
meetings-summary-none = Pas encore de résumé.
meetings-summary-after-end = Le résumé peut être généré une fois la réunion terminée et transcrite.
meetings-transcript = Transcription
meetings-transcript-empty = Pas encore de transcription.
meetings-export-md = Exporter en .md
meetings-export-pdf = Exporter en PDF
meetings-export-pdf-all = Tout exporter en PDF
meetings-export-pdf-title = Où enregistrer le fichier PDF ?
meetings-export-title = Où enregistrer le fichier Markdown ?
meetings-export-done = Fichier enregistré.
meetings-export-failed = Le fichier n’a pas pu être enregistré.
meetings-copy-markdown = Copier en Markdown
meetings-copy-transcript = Copier la transcription
meetings-chat = Chat
meetings-chat-hint = Posez une question sur cette réunion…
meetings-chat-send = Envoyer
meetings-chat-stop = Arrêter
meetings-chat-clear = Effacer la conversation
meetings-chat-clear-title = Effacer la conversation ?
meetings-chat-clear-body = Les questions et les réponses de cette réunion seront supprimées définitivement. La transcription, le résumé et vos notes sont conservés.
meetings-chat-copy = Copier
meetings-chat-thinking = Réflexion en cours…
meetings-chat-empty-title = Posez vos questions
meetings-chat-empty-body = L’IA répond uniquement à partir de la transcription, du résumé et de vos notes. La conversation est gardée avec la réunion.
meetings-chat-suggest-decisions = Quelles décisions ont été prises ?
meetings-chat-suggest-actions = Qui doit faire quoi, et pour quand ?
meetings-chat-suggest-missed = Qu’est-ce que j’ai pu rater ?
meetings-summary-copy = Copier le résumé
meetings-notes-autosave = Vos notes sont enregistrées automatiquement et transmises à l’IA avec la transcription.

## Live meeting
meetings-live-title = Enregistrement
meetings-live-mic-on = Micro : activé
meetings-live-mic-off = Micro : coupé
meetings-live-system-on = Audio du système : activé
meetings-live-system-off = Audio du système : désactivé
meetings-live-pending =
    { $count ->
        [one] { $count } segment en attente de transcription
       *[other] { $count } segments en attente de transcription
    }
meetings-live-mute = Couper le micro
meetings-live-unmute = Réactiver le micro
meetings-live-stop = Arrêter la réunion
meetings-live-pause = Mettre en pause
meetings-live-resume = Reprendre
meetings-live-paused = En pause
meetings-live-paused-note = Rien n’est enregistré et le micro est libéré. Vous pouvez fermer l’ordinateur : la réunion reprendra là où elle s’est arrêtée quand vous cliquerez sur « Reprendre ».
meetings-mark = ★ Marquer ce moment
meetings-mark-hint = Met en avant ce qui vient d’être dit (les 30 dernières secondes et les 15 suivantes) dans la transcription et le résumé. Raccourci : ⌃⌥M.
meetings-mark-row = ★ Moment important · { $time }
meetings-mark-remove = Retirer
meetings-live-note = Fermer les fenêtres n’arrête pas l’enregistrement. Utilisez « Arrêter la réunion » pour le terminer.

## Floating meeting panel
panel-tab-transcript = Transcription
panel-tab-notes = Notes
panel-notes-hint = Enregistrées automatiquement, avec la réunion, et transmises à l’IA.
panel-tab-chat = Chat
panel-chat-empty = Posez une question sur ce qui a été dit jusqu’ici.
panel-title = Réunion VoiceCraft
panel-open = Ouvrir dans VoiceCraft
panel-all-meetings = Toutes les réunions

## Prompts
prompts-new = Nouveau prompt
prompts-new-name = Nouveau prompt
prompts-restore-default = Restaurer le prompt par défaut
prompts-restore-hint-builtin = Réécrit ce prompt avec le texte d’origine.
prompts-restore-hint-custom = Revient au prompt par défaut. Ce prompt personnalisé n’est pas modifié.
prompts-default-label = { $name } (par défaut)
prompts-in-use-label = { $name } · utilisé
prompts-name = Nom
prompts-body = Texte du prompt
prompts-empty = Aucun prompt à afficher.
prompts-use-summaries = Utiliser pour les résumés
prompts-use-merges = Utiliser pour les fusions
prompts-confirm-delete-title = Supprimer « { $name } » ?
prompts-confirm-delete-body = Ce prompt sera supprimé définitivement.

## Settings
settings-option-system = Système
settings-language = Langue de l’interface
settings-ui-language-en = English
settings-ui-language-fr = Français
settings-ui-scale = Taille de l'interface
settings-ui-scale-hint = Aussi au clavier : ⌘ + pour agrandir, ⌘ − pour réduire, ⌘ 0 pour revenir à la taille normale.
settings-ui-scale-small = Petite
settings-ui-scale-medium = Normale
settings-ui-scale-large = Grande
settings-ui-scale-xl = Très grande
settings-theme = Thème
settings-theme-light = Clair
settings-theme-dark = Sombre
settings-updates = Mises à jour
settings-updates-auto-check = Rechercher les mises à jour automatiquement
settings-updates-auto-install = Télécharger et installer automatiquement
settings-updates-check-now = Vérifier maintenant
settings-updates-checking = Vérification…
settings-updates-last-checked = Dernière vérification : { $date }
settings-updates-never = jamais
settings-updates-installed = Version installée : { $version }
settings-updates-waiting = Une mise à jour s’installera à la fin de l’enregistrement en cours.
settings-about = À propos
settings-licences = Licences tierces

settings-shortcut = Raccourci
settings-volume-value = { $percent } %
key-space = Espace
settings-shortcut-change = Modifier
settings-shortcut-reset = Rétablir { $shortcut }
settings-shortcut-listening = Appuyez sur votre raccourci… (Échap pour annuler)
settings-shortcut-saved = Raccourci enregistré
settings-shortcut-needs-modifier = Ajoutez ⌘, ⌥, ⌃ ou fn : une touche seule bloquerait la saisie.
settings-shortcut-reserved = Ce raccourci est déjà utilisé par macOS.
settings-shortcut-no-accessibility = Autorisez l’accessibilité pour enregistrer un raccourci.
settings-shortcut-tip = Astuce : une touche de modification seule fonctionne aussi, par exemple ⌥ droite (par défaut) ou fn. Taper un caractère avec elle (comme « {"{"} ») ne lance pas de dictée.
key-side-right = droite
key-return = Retour
key-tab = Tab
key-delete = Effacer
key-forward-delete = Suppr
key-escape = Échap
key-home = Début
key-end = Fin
key-page-up = Page préc.
key-page-down = Page suiv.
key-keypad-enter = Entrée
key-unknown = Touche { $code }
settings-mode = Mode
settings-mode-hold-or-tap = Maintenir ou appuyer
settings-mode-hold-only = Maintenir, ou double appui
settings-mode-toggle = Bascule
settings-mode-hold-or-tap-help = Maintenez le raccourci pendant que vous parlez, ou appuyez une fois pour démarrer et une autre fois pour arrêter.
settings-mode-hold-only-help = Maintenez le raccourci pendant que vous parlez. Pour dicter sans tenir la touche, appuyez deux fois rapidement ; un appui arrête.
settings-mode-toggle-help = Appuyez sur le raccourci pour démarrer, puis encore pour arrêter.
settings-microphone = Microphone
settings-mic-default = Par défaut du système
settings-mic-missing = Microphone indisponible
settings-sensitivity = Sensibilité d’entrée
settings-sensitivity-normal = Normale
settings-sensitivity-low = Faible
settings-sensitivity-off = Désactivée
settings-max-minutes = Durée maximale d’une dictée (minutes)
settings-sounds = Jouer des sons
settings-volume = Volume
settings-add-space = Ajouter une espace après le collage
settings-copy-only = Copier seulement (ne jamais coller)
settings-show-in-dock = Afficher dans le Dock
settings-show-in-dock-hint = VoiceCraft apparaît aussi dans le Dock et dans ⌘ Tab ; un clic sur son icône ouvre la fenêtre. Sinon, il reste seulement dans la barre des menus.
settings-diagnostic = Aide
settings-diagnostic-help = Quelque chose ne marche pas ? Copiez le diagnostic et collez-le dans votre message : il contient la version, l'état de l'app et des messages techniques. Il ne contient ni dictée, ni transcription, ni note, ni question, ni nom, ni clé.
settings-diagnostic-copy = Copier le diagnostic
settings-diagnostic-reveal = Afficher le fichier journal
settings-my-voice = Reconnaître ma voix
settings-my-voice-hint = VoiceCraft apprend votre voix pendant vos dictées pour savoir quelles phrases d'une réunion sont les vôtres. Seule une empreinte (une suite de nombres) est gardée, sur ce Mac, jamais l'audio.
settings-my-voice-known = Voix apprise
settings-my-voice-learning = Pas encore apprise : faites quelques dictées
settings-my-voice-forget = Oublier ma voix
settings-open-panel = Ouvrir le panneau flottant au début d'une réunion
settings-open-panel-hint = Désactivé, seule la pilule s'affiche : un clic dessus ouvre le panneau.
auto-summary-question = Écrire les résumés tout seul enverrait le texte de chaque réunion (transcription, notes, noms) à { $service }, un service en ligne, dès qu'elle se termine. Tant que vous n'avez pas accepté, aucun résumé ne part tout seul.
auto-summary-allow = Autoriser
auto-summary-allow-now = Autoriser et résumer
auto-summary-refuse = Non, seulement quand je le demande
auto-summary-allowed = Envoi automatique autorisé vers { $service }. Désactivez l'option pour retirer votre accord.
settings-auto-summary = Résumé à la fin de la réunion
settings-auto-summary-hint = Quand une réunion ou un fichier transcrit est terminé, le résumé s'écrit tout seul avec le fournisseur d'IA choisi plus haut.
settings-light-cleanup = Nettoyage léger
settings-light-cleanup-hint = Retire les hésitations (« euh », « heu ») et les mots répétés par erreur, en français et en anglais.
settings-voice-commands = Commandes vocales (anglais)
settings-dictation-languages = Langues de dictée
settings-dictation-languages-help = Au moins une langue est requise.
settings-engine = Moteur de reconnaissance
settings-engine-parakeet = Parakeet Ultra — moteur principal
settings-engine-permanent = Parakeet Ultra est le moteur de reconnaissance permanent de VoiceCraft. Il ne peut être ni retiré, ni désactivé, ni remplacé.
settings-engine-whisper = Whisper Large v3 Turbo
settings-engine-apple-speech = Apple Speech
settings-engine-later = { $name } : disponible dans une version ultérieure

settings-system-audio = Capturer l’audio du système pendant les réunions
settings-summary-language = Langue du résumé
settings-summary-language-same = Celle de la réunion
settings-provider = Fournisseur d’IA
settings-provider-ollama = Ollama (local)
settings-provider-openai = Autre
settings-base-url = URL de base
settings-model = Modèle
settings-model-hint = Nom du modèle
settings-api-key = Clé d’API
settings-api-key-save = Enregistrer la clé
settings-api-key-remove = Supprimer la clé
settings-api-key-present = Clé enregistrée
settings-api-key-where = Obtenez une clé sur { $site }.
settings-provider-anthropic = Claude
settings-provider-anthropic-desc = Modèles d’Anthropic. Il suffit de votre clé d’API.
settings-provider-chatgpt = ChatGPT
settings-provider-chatgpt-desc = Modèles d’OpenAI. Il suffit de votre clé d’API.
settings-provider-mistral = Mistral
settings-provider-mistral-desc = Modèles de Mistral AI, hébergés en Europe. Il suffit de votre clé d’API.
settings-provider-ollama-desc = Modèles exécutés sur ce Mac avec Ollama. Rien ne quitte votre ordinateur.
settings-provider-openai-desc = Autre service compatible OpenAI : indiquez son adresse, un modèle et une clé.
settings-model-other = Autre modèle…
settings-model-main = Modèle principal
settings-task-models = Modèle pour chaque tâche
settings-task-models-hint = Chaque tâche utilise le modèle principal, sauf si vous en choisissez un autre. Par exemple, un modèle rapide pour les dictées et un plus puissant pour les résumés.
settings-task-model-dictation = Mise au propre des dictées
settings-task-model-summary = Résumés et fusions de réunions
settings-task-model-chat = Questions sur les réunions
settings-task-model-main = Modèle principal
settings-task-model-main-named = Modèle principal ({ $model })
settings-ai-dictation = Mise au propre des dictées
settings-ai-summaries = Résumés de réunion
settings-ai-mcp = Accès des apps d’IA (MCP)
settings-share-vocabulary = Donner mon vocabulaire à l’IA
settings-share-vocabulary-hint = Les mots de l’onglet Vocabulaire sont envoyés avec la transcription, pour que l’IA écrive correctement les noms propres et les termes techniques dans les résumés, les fusions et les réponses.
settings-ai-cleanup-moved = La mise au propre des dictées avec l’IA se règle dans l’onglet « IA et MCP ».
settings-models-loading = Chargement des modèles…
settings-models-refresh = Actualiser
settings-test = Tester
settings-test-running = Test en cours…
settings-test-ok = Le fournisseur répond correctement.
settings-provider-note = Le prompt de résumé par défaut et la règle de langue s’appliquent à tous les fournisseurs.

settings-prompts-summary = Prompts de résumé
settings-prompts-merge = Prompts de fusion
settings-prompts-ask = Chat
settings-prompts-ask-note = Instructions données à l’IA quand vous posez une question dans l’onglet Chat d’une réunion.
settings-chat-instructions = Instructions de l’IA
settings-chat-suggestions = Questions proposées
settings-chat-suggestions-note = Affichées dans l’onglet Chat d’une réunion tant que la conversation est vide : un clic pose la question. Six au maximum.
settings-chat-suggestion-hint = Par exemple : Quels chiffres ont été cités ?
settings-chat-suggestion-remove = Retirer
settings-chat-suggestion-add = Ajouter une question
settings-chat-suggestions-restore = Rétablir les questions par défaut

settings-history-enabled = Conserver un historique des dictées
settings-retention = Conserver l’historique
settings-retention-forever = Pour toujours
settings-retention-last-100 = 100 dernières
settings-retention-3-days = 3 jours
settings-retention-2-weeks = 2 semaines
settings-retention-3-months = 3 mois

permission-system-audio-name = Enregistrement de l’audio du système
permission-system-audio-why = Nécessaire pour transcrire les autres participants d’une visio. Sans elle, seul votre micro est enregistré (macOS ne fournit que du silence).
panel-system-audio-missing = Seul votre micro est enregistré : autorisez l’audio du système pour transcrire les autres participants.
panel-system-audio-allow = Autoriser

## Accessibility entry left from an older build
permission-accessibility-stale-help = Déjà activé dans les Réglages Système ? macOS garde peut-être une entrée d'une ancienne copie de VoiceCraft. Dans cette liste, sélectionnez VoiceCraft, retirez-la avec « − », puis relancez VoiceCraft et autorisez-la à nouveau.
permission-relaunch = Relancer VoiceCraft

panel-transcript-waiting = La transcription apparaît ici au fil de la réunion, quelques secondes après chaque pause.

prompt-name-lecture = Cours

pill-resting-hint = Maintenez { $shortcut } pour dicter

# Titres de page : la partie entre astérisques est mise en italique.
title-home = Bonjour, *on dicte ?*
title-meetings = Vos *réunions*
title-history = Votre *historique*
title-vocabulary = Votre *vocabulaire*
title-settings = Vos *réglages*
title-onboarding-permissions = Quelques *autorisations*
title-onboarding-model = Le *modèle vocal*
title-onboarding-try = À vous de *parler*

home-hero = Maintenez { $shortcut } et *parlez.*
home-hero-sub = Votre voix reste sur ce Mac : tout est transcrit en local.
home-week = Cette semaine
home-stat-words = mots dictés
home-stat-dictations = dictées
home-stat-saved = minutes gagnées
home-totals = Depuis le début : { $words } mots dictés · { $meetings } { $meetings ->
    [one] réunion
   *[other] réunions
}

model-tag-ready = Prêt
model-tag-missing = À télécharger
model-tag-downloading = Téléchargement…
model-tag-loading = Chargement…
model-tag-failed = Erreur
model-tag-unknown = Vérification…

settings-show-pill = Afficher la pilule au repos
settings-show-pill-hint = Une petite barre en bas de l'écran : survolez-la pour voir le raccourci, cliquez dessus pour dicter.
settings-pill-position = Position de la pilule
settings-pill-position-left = En bas à gauche
settings-pill-position-center = En bas au centre
settings-pill-position-right = En bas à droite
selection-count =
    { $count ->
        [one] { $count } sélectionnée
       *[other] { $count } sélectionnées
    }
selection-clear-all = Tout désélectionner
ai-error-billing = Le compte du fournisseur n’a pas de crédit ou la facturation n’est pas activée.
ai-error-refused = Le modèle a refusé la demande.
ai-error-no-key = Aucune clé d’API n’est enregistrée pour ce fournisseur : ajoutez-la dans Réglages › IA et MCP.
ai-error-busy = Une autre demande à l’IA était en cours.
panel-stop = Arrêter
nav-stats = Statistiques
title-stats = Vos *statistiques*
stats-period-7d = 7 jours
stats-period-30d = 30 jours
stats-period-12m = 12 mois
stats-period-all = Tout
stats-words = mots dictés
stats-dictations = dictées
stats-saved = minutes gagnées
stats-wpm = mots par minute
stats-meetings = réunions enregistrées
stats-meetings-time = en réunion
stats-duration-hm = { $hours } h { $minutes } min
stats-duration-m = { $minutes } min
stats-chart-days = Mots dictés par jour
stats-chart-months = Mots dictés par mois
stats-chart-hover = { $label } : { $words } { $words ->
    [one] mot
   *[other] mots
}
stats-day-format = %d/%m
stats-month-format = %m/%y
stats-apps = Applications les plus utilisées
stats-apps-count = { $count } { $count ->
    [one] dictée
   *[other] dictées
}
stats-languages = Langues utilisées
stats-empty = Rien à afficher pour l’instant
stats-empty-body = Dictez quelques phrases et vos statistiques apparaîtront ici.
stats-app-other = Autre

# Meeting audio (recordings kept on this Mac)
size-kb = { $n } Ko
size-mb = { $n } Mo
size-gb = { $n } Go
decimal-point = ,
meetings-audio-tag = Audio
meetings-audio-label = Enregistrement
meetings-audio-in-progress = Enregistrement en cours
meetings-audio-listen = Écouter
player-play = Lire
player-pause = Pause
player-seek = Position de lecture
player-close = Fermer le lecteur
meetings-audio-reveal = Afficher dans le Finder
meetings-audio-export = Exporter…
meetings-audio-export-title = Exporter l’enregistrement
meetings-audio-delete = Supprimer l’audio
meetings-audio-delete-title = Supprimer cet enregistrement ?
meetings-audio-delete-body = Le fichier audio est supprimé de ce Mac. La transcription et le résumé sont conservés.
meetings-retranscribe = Retranscrire
meetings-retranscribe-hint = Transcrit à nouveau l'enregistrement avec le modèle et les réglages actuels.
meetings-retranscribe-title = Retranscrire cette réunion ?
meetings-retranscribe-body = L'enregistrement est transcrit à nouveau avec le modèle de transcription, le vocabulaire et les réglages actuels, et les voix sont reconnues de nouveau. Les nouvelles lignes remplacent les lignes actuelles : vos corrections et les noms donnés aux personnes sont perdus. Le résumé, les notes et le chat sont conservés.
meetings-retranscribe-confirm = Retranscrire
meetings-retranscribing = Nouvelle transcription de l'enregistrement… { $percent } %
meetings-recovering = Fin de cette réunion interrompue (l'app ou le Mac s'est arrêté)… { $percent } %
meetings-retranscribe-failed = L'enregistrement n'a pas pu être transcrit à nouveau ; les lignes ont été gardées telles quelles.
meetings-line-listen = Écouter à partir d'ici
meetings-line-edit = Corriger cette ligne
meetings-line-who = Dit par
meetings-line-save = Enregistrer
meetings-line-empty = Une ligne ne peut pas être vide.
meetings-vocab-offer = Ajouter « { $heard } » → « { $meant } » au vocabulaire ? Vos prochaines dictées et réunions l'écriront ainsi.
meetings-vocab-offer-add = Ajouter au vocabulaire
meetings-vocab-offer-no = Non merci
meetings-vocab-offer-done = Ajouté au vocabulaire.
meetings-vocab-offer-exists = Cette expression est déjà dans le vocabulaire.
settings-audio = Audio des réunions
settings-audio-keep = Garder l’audio des réunions
settings-audio-keep-hint = Les enregistrements restent sur ce Mac, dans le dossier de VoiceCraft. Ils ne sont jamais envoyés nulle part, pas même à l’IA.
settings-audio-retention = Garder les enregistrements
settings-audio-retention-hint = Les enregistrements plus anciens sont supprimés automatiquement ; les transcriptions restent.
settings-audio-retention-forever = Toujours
settings-audio-retention-days =
    { $count ->
        [one] { $count } jour
       *[other] { $count } jours
    }
settings-audio-empty = Aucun audio de réunion sur ce Mac.
settings-audio-summary =
    { $count ->
        [one] { $count } enregistrement · { $size }
       *[other] { $count } enregistrements · { $size }
    }
settings-audio-more =
    { $count ->
        [one] Et { $count } enregistrement plus ancien.
       *[other] Et { $count } enregistrements plus anciens.
    }
settings-audio-row-delete = Supprimer
settings-audio-open-folder = Ouvrir le dossier
settings-audio-delete-all = Supprimer tout l’audio des réunions
settings-audio-confirm-all-title =
    { $count ->
        [one] Supprimer { $count } enregistrement ?
       *[other] Supprimer { $count } enregistrements ?
    }
settings-audio-confirm-all-body = { $size } seront libérés sur ce Mac. Les transcriptions et les résumés des réunions sont conservés. Cette action est irréversible.
settings-folder-audio = Audio des réunions
settings-folder-audio-hint = Les enregistrements de vos réunions (un dossier par réunion).
notes-tool-title = Titre
notes-tool-bold = Gras
notes-tool-italic = Italique
notes-tool-strike = Barré
notes-tool-bullets = Liste à puces
notes-tool-numbers = Liste numérotée
notes-tool-tasks = Cases à cocher
notes-tool-quote = Citation
notes-tool-rule = Séparateur

## Meeting alerts (pill: short; main window: full sentence)
pill-alert-model-not-ready = Modèle vocal pas prêt : réunion non démarrée
pill-alert-mic-lost = Micro coupé · reconnexion…
pill-alert-mic-back = Micro de retour
pill-alert-audio-not-saved = Le son n’est plus enregistré
pill-alert-parts-missed =
    { $count ->
        [one] { $count } passage non transcrit
       *[other] { $count } passages non transcrits
    }
meeting-alert-model-not-ready = La réunion n’a pas démarré : le modèle vocal n’est pas prêt. Terminez son téléchargement dans Réglages › Transcription, puis réessayez.
pill-alert-summary-failed = Le résumé n’a pas pu être écrit
meeting-alert-summary-failed = Le résumé n’a pas pu être écrit. Ouvrez la réunion pour voir pourquoi et réessayer.
pill-alert-marked = Moment marqué ★
meeting-alert-marked = Moment marqué comme important.
meetings-summary-failed = Le résumé n’a pas pu être écrit.
meetings-summary-retry = Réessayer
meeting-alert-mic-lost = Le micro s’est coupé pendant la réunion. VoiceCraft le cherche à nouveau et reprend tout seul ; ce qui a été dit avant est gardé.
meeting-alert-mic-back = Le micro fonctionne de nouveau : la réunion continue.
meeting-alert-audio-not-saved = Le son de la réunion ne peut plus être gardé (disque plein ?). La transcription continue.
meeting-alert-parts-missed =
    { $count ->
        [one] Un passage de la réunion n’a pas pu être transcrit. Si l’enregistrement est gardé, « Retranscrire » peut le rattraper.
       *[other] { $count } passages de la réunion n’ont pas pu être transcrits. Si l’enregistrement est gardé, « Retranscrire » peut les rattraper.
    }
panel-mic-lost = Le micro s’est coupé : reconnexion en cours. Vérifiez qu’il est branché.
quit-confirm-title = Une réunion est en cours d’enregistrement
quit-confirm-body = VoiceCraft arrête la réunion, garde ce qui a été enregistré et termine la transcription avant de quitter.
quit-confirm-yes = Arrêter et quitter
