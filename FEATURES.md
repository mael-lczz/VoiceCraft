# FEATURES — VoiceCraft

Spécification fonctionnelle de VoiceCraft, classée par version cible.

Version : **0.1** = livré dans la v0.1 · **0.2+** = prévu plus tard · **—** = hors périmètre.
Statut : ⬜ à faire · 🟨 partiel · ✅ fait.

## 1. Moteurs de transcription

| Fonctionnalité | Comportement attendu | Cible | Statut |
|---|---|---|---|
| **Parakeet Ultra** | Moteur par défaut, obligatoire et permanent : impossible à supprimer, désactiver ou remplacer comme moteur principal. Modèle `moondream/parakeet-ultra` (0,6 Md de paramètres, 25 langues européennes, ponctuation), version CoreML `FluidInference/parakeet-ultra-coreml` exécutée sur le Neural Engine depuis Rust. | 0.1 | ✅ |
| Téléchargement du modèle | Parakeet Ultra se télécharge au premier lancement, avec barre de progression, vérification SHA-256 et reprise après interruption ; message clair si le disque est plein ou si l'appareil est hors ligne. Une mise à jour de l'application ne supprime jamais le modèle. | 0.1 | ✅ |
| Filtre d'alphabet « Langues de dictée » (Parakeet Ultra) | Empêche les caractères d'un autre alphabet quand les langues choisies partagent le même. *v0.1 : les langues de dictée servent à détecter la langue (nettoyage, typographie) ; le filtre d'alphabet arrive en 0.2.* | 0.1 | 🟨 |
| Aperçu en direct | Ré-analyse la fin de l'audio toutes les 0,7 s et l'affiche au-dessus de la pilule ; désactivable dans Réglages › Dictée. | 0.3 | ✅ |
| Booster de phrases (CTC 110M) | Second modèle (~100 Mo) qui corrige l'orthographe des mots du vocabulaire. Anglais seulement. Moteur complémentaire. | 0.2+ | ⬜ |
| Choix du modèle de transcription (Réglages › Transcription) | Modèles open source uniquement : Parakeet Ultra (par défaut) et Parakeet TDT 0.6B v3 (NVIDIA), téléchargés en arrière-plan, utilisables et supprimables. Parakeet v2 (anglais), 110M et d'autres modèles open source viendront ensuite. Pas d'Apple Speech (100 % Rust). | 0.2 | 🟨 |
| Transcription par API (Sarvam, Smallest, compatible OpenAI) et abonnement Codex | En complément. L'audio est envoyé au fournisseur choisi. | 0.2+ | ⬜ |

## 2. Dictée

| Fonctionnalité | Comportement attendu | Cible | Statut |
|---|---|---|---|
| Raccourci de dictée (⌥ droite par défaut depuis 0.5 ; ⌥ Espace avant) | Raccourci global configurable, pouvant être une combinaison ou un modificateur seul. Capturé par CGEventTap (keyDown, keyUp, flagsChanged). | 0.1 | ✅ |
| Modes : maintenir ou taper / maintenir seulement / basculer | Un appui plus long que 0,3 s est traité comme un maintien, un appui plus court comme un tap. | 0.1 | ✅ |
| Annulation par Échap | Échap annule la dictée en cours ; il n'est capturé que pendant une session de dictée. Raccourci d'annulation personnalisé prévu en 0.2+. | 0.1 | ✅ |
| Collage dans l'application active | Le texte est placé dans le presse-papiers, puis ⌘V est simulé par CGEvent vers le processus cible (touche V résolue selon la disposition du clavier). Le presse-papiers est restauré après 750 ms. Si l'application ou le champ actif a changé, si l'accessibilité est absente ou si le presse-papiers a changé entre-temps, le texte est seulement copié. | 0.1 | ✅ |
| Espace après collage, copie seule | Options : ajouter une espace après le texte collé ; ne faire que la copie dans le presse-papiers. | 0.1 | ✅ |
| Nettoyage léger | Retire les hésitations et les mots répétés par erreur. Anglais (0.1) et français (0.4) ; s'applique aussi aux réunions. | 0.1 | ✅ |
| Nettoyage moyen (LLM) | Réécriture du texte par le fournisseur de nettoyage configuré, avec garde-fous. | 0.2 | ✅ |
| Commandes vocales (« comma », « new line », « scratch that », @, #, %, domaines) | Transforme les commandes dictées en ponctuation, sauts de ligne ou symboles. Anglais seulement. | 0.1 | ✅ |
| Nombres dictés → chiffres | Convertit les nombres dictés en chiffres, dans toutes les langues à espaces. | 0.2 | ✅ |
| Mise en page d'e-mail dictée | Met en forme un e-mail dicté. Anglais seulement. *v0.2 : via le nettoyage par IA (ton « e-mails »), toutes langues.* | 0.2 | 🟨 |
| Dictée et mise en forme (fn ⌃) | Mise en forme du texte dicté par LLM selon la catégorie de l'application. | 0.2+ | ⬜ |
| Nettoyage du texte sélectionné | Réécrit le texte sélectionné via l'accessibilité. | 0.2+ | ⬜ |
| Style : ton par application, modes d'écriture, contexte de l'écran, OCR | Page de style, placée dans Réglages › Dictée. *v0.2 : ton par type d'app (e-mail, messagerie, notes, code, autre) dans le nettoyage par IA ; pas de lecture de l'écran.* | 0.2 | 🟨 |
| Envoi automatique (Entrée ou touche choisie) | Après le collage, appuie sur Entrée (ou sur une touche choisie) après un compte à rebours. | 0.2 | ✅ |
| Pause de la musique, baisse du son des autres applications | Met en pause Music ou Spotify par Apple Events ; coupe le son des autres applications par un tap Core Audio. *v0.2 : baisse du son du Mac pendant la dictée (jamais pendant une réunion) ; plus de pause de la musique.* | 0.2 | 🟨 |
| Sons de dictée | Sons système à chaque étape, avec réglage du volume. | 0.1 | ✅ |
| Choix du micro, sensibilité d'entrée | Micro désigné par son identifiant Core Audio ; seuils de sensibilité 0,002 / 0,0005 / 0. | 0.1 | ✅ |
| Dictées échouées (« Non transcrit ») | Audio conservé jusqu'à 7 jours (20 fichiers, 1 Go maximum), avec action « Réessayer ». | 0.2+ | ⬜ |
| Dictées longues | Arrêt dur des dictées trop longues ; pas de demande de confirmation à 10 min. | 0.1 | ✅ |
| Déchargement du modèle inactif, préchauffage | Le modèle est déchargé quand il est inactif et préchauffé avec un signal synthétique d'une seconde. | 0.1 | ✅ |

## 3. Pilule d'enregistrement (capsule)

| Fonctionnalité | Comportement attendu | Cible | Statut |
|---|---|---|---|
| Panneau flottant non activant | Position bas centre, gauche ou droite (réglage, 0.4) ; visible sur tous les Spaces. | 0.1 | ✅ |
| Barre d'outils au survol | Au repos, petite pilule. Au survol : micro, démarrer une réunion, ouvrir les notes. Interface épurée. *reportée (DECISIONS D27).* | 0.2 | ✅ |
| Pilule pendant une réunion | Discrète : une petite onde sonore qui suit le son de la réunion, sans point rouge ni texte (le minuteur s'affiche au survol). Clic, clic droit ou action VoiceOver : réaffiche le panneau flottant de la réunion. N'arrête jamais l'enregistrement. | 0.1 | ✅ |
| Cartes d'état | Cartes avec compte à rebours pour l'échec, la dictée non collée (bouton « Copier ») et la dictée annulée (bouton « Annuler »). *v0.1 : messages courts dans la pilule ; le bouton Copier sur la carte arrive en 0.2 (le texte est déjà dans le presse-papiers).* | 0.1 | 🟨 |
| Invite de détection de réunion | Propose de démarrer une réunion, déclenchée par l'activité du micro et les titres de fenêtres. | 0.2 | ✅ |

## 4. Réunions

| Fonctionnalité | Comportement attendu | Cible | Statut |
|---|---|---|---|
| Enregistrement micro (« Moi ») et audio système (« Eux ») | Tap de processus Core Audio (macOS 14.2+) ; segments de 3 à 15 s découpés aux pauses ; capture au vrai débit de la sortie audio. | 0.1 | ✅ |
| Transcription en direct, segments horodatés | File de transcription sérielle par réunion, avec nettoyage léger et vocabulaire. | 0.1 | ✅ |
| Couper le micro pendant la réunion | Bouton dans la barre d'outils. | 0.1 | ✅ |
| Mettre une réunion en pause | « Mettre en pause » / « Reprendre » dans la fenêtre flottante et la page de la réunion : le micro et l'audio du système sont libérés, le Mac peut se mettre en veille, la réunion reste ouverte. Le temps de pause ne compte ni dans la durée, ni dans l'enregistrement audio, ni dans les horaires des lignes. | 0.6.2 | ✅ |
| **Arrêt** | Seul le bouton **Stop** de la vue réunion (fenêtre principale ou panneau flottant) arrête. Fermer une fenêtre n'arrête jamais l'enregistrement ni la transcription. | 0.1 | ✅ |
| Notes libres « Mes notes » | Modifiables pendant l'enregistrement ; éditeur avec listes, cases à cocher, titres, citations et séparateurs ; même texte dans l'app et le panneau flottant (0.4.3). | 0.1 | ✅ |
| Identification des locuteurs | « Personne 1 », « Personne 2 »… (empreinte vocale pyannote community-1, Core ML), renommables ; aussi pour les voix entendues par le micro, et la voix de l'utilisateur apprise de ses dictées (0.4.3). | 0.3 | ✅ |
| Suppression de l'écho du micro | v0.1 : filtre par le texte (une phrase de « Moi » qui répète ce que « Eux » vient de dire est retirée). Annulation d'écho acoustique en 0.2+. | 0.1 | 🟨 |
| **Résumé** : aperçu, points clés, décisions, actions ; empreinte de la source ; condensation des textes longs | Prompt de résumé personnalisable : il remplace les instructions par défaut, pour tous les fournisseurs. Trois presets modifiables (compte rendu client, point d'équipe, entretien) et « Rétablir le prompt par défaut ». La langue du résumé s'applique toujours. | 0.1 | ✅ |
| **Fusion de réunions** | Sélection multiple, puis fusion avec un prompt choisi dans une liste (prompt par défaut, prompts enregistrés, « Nouveau prompt », « Rétablir le prompt par défaut »). Crée une nouvelle réunion et conserve les réunions sources ; dans la liste, la fusion est un cadre qui regroupe ses réunions sources (0.6.1). L'édition des prompts se fait uniquement dans Réglages › Prompts. | 0.1 | ✅ |
| Sélection multiple, suppression en lot | Sélection de plusieurs réunions et suppression en lot, avec confirmation. | 0.1 | ✅ |
| **Chat d'une réunion** (onglet Chat) | Questions sur une réunion, réponses de l'IA tirées de la transcription, du résumé et des notes ; questions proposées modifiables dans Réglages › Prompts › Chat ; conversation gardée avec la réunion, effaçable. Utilise le prompt Ask de Réglages › Prompts. | 0.1 | ✅ |
| **Onglets d'une réunion** | Transcription, Résumé, Mes notes, Chat. Résumés et réponses mis en forme (titres, listes, gras). | 0.1 | ✅ |
| Ask sur toutes les réunions, avec réponses citées | Questions posées sur l'ensemble des réunions, avec citations. | 0.2 | ✅ |
| Panneau flottant (fenêtre de réunion ancrée à droite) | Deux boutons bien visibles : « Ouvrir dans VoiceCraft » et « Toutes les réunions » (ferme le panneau et ouvre la liste). Tout arrêt ferme le panneau. | 0.1 | ✅ |
| Liste groupée par jour, recherche | Liste des réunions groupée par jour, avec recherche. | 0.1 | ✅ |
| Copier en Markdown / copier la transcription | Copie dans le presse-papiers, au format Markdown ou en transcription seule. | 0.1 | ✅ |
| Transcrire des fichiers et des liens (yt-dlp) | Transcription de fichiers audio ou vidéo et de liens. *v0.2 : fichiers audio et vidéo ; les liens ne sont pas pris en charge (pas de téléchargeur tiers).* | 0.2 | 🟨 |

## 5. Historique et vocabulaire

| Fonctionnalité | Comportement attendu | Cible | Statut |
|---|---|---|---|
| Historique : recherche, copie, correction, texte brut, suppression | Recherche, copie et correction des dictées ; accès au texte brut (avant correction) ; suppression. | 0.1 | ✅ |
| Sélection multiple, suppression en lot | Sélection multiple et suppression en lot, avec confirmation, ainsi que « Supprimer tout l'historique ». | 0.1 | ✅ |
| Statistiques gardées après suppression | La confirmation demande s'il faut garder les statistiques des dictées ou réunions supprimées (chiffres seulement, jamais le texte), avec « Ne plus demander » ; choix modifiable et « Réinitialiser mes statistiques » dans Réglages › Mes données. | 0.6.1 | ✅ |
| Conservation | Durée réglable : toujours, 100 dernières entrées, 3 jours, 2 semaines ou 3 mois. Une protection contre les sauts d'horloge évite les suppressions intempestives. | 0.1 | ✅ |
| Désactiver l'historique | Option pour cesser d'enregistrer l'historique. | 0.1 | ✅ |
| Export JSON | Export de l'historique au format JSON, depuis le menu Fichier. | 0.2 | ✅ |
| Vocabulaire : expression → remplacement (200 maximum), indices pour le modèle | Associe une expression à son remplacement (200 entrées maximum) et transmet des indices au modèle. *v0.1 : remplacements après transcription ; les indices pour le modèle arrivent en 0.2.* | 0.1 | 🟨 |
| Apprentissage des corrections | Surveillance des corrections par l'accessibilité, relecture par LLM. *Abandonné (2026-11-28).* | — | ❌ |

## 6. Fournisseurs d'IA (résumés, Ask, nettoyage)

| Fournisseur | Comportement attendu | Cible | Statut |
|---|---|---|---|
| Ollama | Appels HTTP vers `127.0.0.1:11434/api/{tags,show,chat}`, avec `num_ctx` à 8192. *analyse des réponses testée ; pas de test réel (Ollama absent de ce Mac).* | 0.1 | ✅ |
| Endpoint compatible OpenAI (+ presets OpenAI, Anthropic, Gemini, OpenRouter) | `POST …/chat/completions` ; clé API stockée dans le trousseau. *vérifié de bout en bout avec un serveur local de test.* | 0.1 | ✅ |
| Claude Code (CLI) | Appel de `claude --print --output-format json …`. | 0.2+ | ⬜ |
| Codex (CLI) | Appel de `codex exec …`. | 0.2+ | ⬜ |
| ~~Apple Intelligence~~ | Abandonné (2026-11-28) : VoiceCraft reste 100 % Rust, sans passerelle Swift. | — | ❌ |
| Qwen intégré (Qwen3.5-2B GGUF, llama.cpp) | Modèle exécuté dans le processus, avec Metal. | 0.2+ | ⬜ |
| Test du modèle de notes | Test du fournisseur avec un échantillon synthétique. | 0.1 | ✅ |
| Modèle par tâche | Réglages › IA et MCP : un modèle principal, et au choix un autre modèle du même fournisseur pour la mise au propre des dictées, les résumés et fusions, les questions sur les réunions (par exemple Mistral Medium pour les dictées, Mistral Large pour les résumés). Tous les réglages d'IA sont dans cet onglet. | 0.6.2 | ✅ |
| Étiquettes d'intervenants | Les prompts fournis, et une consigne ajoutée à tous les prompts, demandent à l'IA de ne jamais écrire « Personne 1 », « Eux », « Moi »… : elle nomme les gens seulement quand leur nom est connu, sinon écrit « un participant », « l'enseignant »… Les prompts fournis jamais modifiés sont mis à jour au lancement. | 0.6.2 | ✅ |

## 7. Application, réglages, plateforme

| Fonctionnalité | Comportement attendu | Cible | Statut |
|---|---|---|---|
| Application de barre des menus | Icône de menu : statut, démarrer la dictée, démarrer une réunion, ouvrir, quitter. Pas d'action « Arrêter la réunion » (voir § 4). | 0.1 | ✅ |
| Fenêtre principale | Barre latérale : Accueil, Réunions, Historique, Vocabulaire, Réglages. Les modèles sont dans Réglages › Dictée et Réglages › Réunions ; À propos est dans Réglages › Général. | 0.1 | ✅ |
| Accueil | Salutation, carte de dictée, dictées récentes et checklist de configuration. | 0.1 | ✅ |
| Statistiques d'usage | Quelques tuiles de statistiques sur l'Accueil. | 0.2 | ✅ |
| Réglages | Sous-onglets : Général, Dictée, Réunions, Prompts, Historique, Permissions. Prompts contient aussi les templates d'Ask. Les options de mise à jour sont dans Général. | 0.1 | ✅ |
| Thèmes | Système, Clair ou Sombre, appliqués à partir de tokens de couleur centralisés. | 0.1 | ✅ |
| Onboarding | Permissions, puis téléchargement de Parakeet Ultra (sans choix de modèle), puis essai d'une dictée. | 0.1 | ✅ |
| Permissions : micro, accessibilité | Statut de chaque permission, avec bouton d'autorisation. | 0.1 | ✅ |
| Permission d'enregistrement audio système | État affiché (onboarding, Réglages › Autorisations), demandée à la première réunion ; le panneau flottant prévient quand seul le micro est enregistré. | 0.1 | ✅ |
| Permissions d'automatisation, d'enregistrement d'écran, de reconnaissance vocale | Demandées selon les fonctionnalités activées. | 0.2+ | ⬜ |
| Ouvrir au démarrage, afficher dans le Dock | Ouverture au démarrage via SMAppService (0.2) ; affichage dans le Dock, un clic sur l'icône rouvre la fenêtre (0.4). | 0.2 | ✅ |
| Toasts | Notifications brèves affichées dans la pilule. | 0.1 | ✅ |
| Serveur MCP (Réglages › IA et MCP) | `voicecraft --mcp`, lecture seule : `list_meetings`, `get_meeting`, `search`, `list_dictations` ; désactivé par défaut ; bouton « Ajouter à Claude ». | 0.5 | ✅ |
| CLI de développement | Sous-ensemble : `--transcribe-file` pour transcrire un fichier. | 0.1 | ✅ |
| Localisation | Fluent, clés stables ; anglais et français complets dès le départ. | 0.1 | ✅ |
| Stockage | Données dans `~/Library/Application Support/VoiceCraft/` : SQLite versionné et `settings.json` versionné. Clés API dans le trousseau (Keychain). | 0.1 | ✅ |
| À propos | Nom, version, une phrase de description, lien vers le site public ou le dépôt (masqué tant qu'il n'existe pas), section « Licences tierces » issue de THIRD_PARTY_NOTICES.md. Rien d'autre. | 0.1 | ✅ |

## 8. Mises à jour

| Fonctionnalité | Comportement attendu | Cible | Statut |
|---|---|---|---|
| Signature des mises à jour | Mises à jour via Sparkle 2, signées en EdDSA ; une mise à jour dont la signature est invalide est refusée. | 0.1 | ✅ |
| Options dans Réglages › Général | « Rechercher automatiquement les mises à jour » (activé par défaut), « Télécharger et installer automatiquement » (désactivé par défaut), « Rechercher maintenant », date de la dernière vérification, version installée. | 0.1 | ✅ |
| Moment d'installation | Aucune installation pendant un enregistrement, une dictée ou une transcription : elle attend la fin ou le prochain lancement. | 0.1 | ✅ |
| Fenêtre de mise à jour | Fenêtre discrète affichant les notes de version, en anglais et en français. | 0.1 | ✅ |
| Données et modèle | Données utilisateur et modèle conservés. Migration des données au démarrage, précédée d'une sauvegarde. | 0.1 | ✅ |
| Script de publication | Compilation du .app, signature locale, archivage, génération de l'appcast. *signature locale et appcast vérifiés ; notarisation prévue mais non testée (pas de compte Apple Developer).* | 0.1 | 🟨 |

## 9. Hors périmètre

| Fonctionnalité | Comportement attendu | Statut |
|---|---|---|
| Intégration calendrier | Aucune intégration avec un calendrier (EventKit, vues, création de notes depuis un événement). | — |
| Télémétrie et analytics | VoiceCraft n'envoie aucune télémétrie ni analytics. Le réseau n'est utilisé que pour le téléchargement des modèles, les fournisseurs d'IA configurés par l'utilisateur et les mises à jour. | — |

## 10. Bilan v0.1 (2026-11-27)

Fait et vérifié automatiquement : 268 tests unitaires (dont les trois tests obligatoires : Parakeet Ultra ne peut être ni retiré, ni désactivé, ni remplacé ; un fichier de modèle à l'empreinte incorrecte est refusé ; une mise à jour est reportée pendant un enregistrement ou une transcription), clippy sans avertissement, transcription réelle français/anglais à environ 140–180× le temps réel, mise à jour 0.1.0 → 0.1.1 réelle sur ce Mac (données et modèle conservés) et refus d'une archive altérée, captures de tous les écrans en clair/sombre et en anglais/français.

Reste à vérifier sur le Mac de l'utilisatrice ou de l'utilisateur (nécessite d'accorder les autorisations) : dictée réelle avec collage dans une autre app, enregistrement d'une réunion avec l'audio du système, résumé avec un vrai fournisseur d'IA, VoiceOver.

Prévu pour la v0.2 (demandes ajoutées le 2026-11-27) : **prénom de l'utilisateur** — demandé dans l'onboarding et modifiable dans les réglages, utilisé à la place de « Moi » dans les transcriptions de réunion et transmis aux résumés pour que l'IA sache qui parle ; **icônes fonctionnelles dans l'interface** — à décider (voir DECISIONS D40). Également prévu : Qwen intégré, Claude Code et Codex comme fournisseurs ; Ask sur toutes les réunions ; aperçu en direct ; moteurs complémentaires (Whisper, reconnaissance Apple) ; locuteurs ; suppression d'écho ; transcription de fichiers ; serveur MCP ; Send to Claude ; barre d'outils de la pilule ; filtre d'alphabet ; export JSON ; ouverture au démarrage.

## v0.3 (2026-11-28)
Aperçu en direct (désactivable), identification des locuteurs, onglet Chat dans le panneau flottant, export PDF, sauvegarde et restauration, recherche globale ⌘K, dernières dictées dans la barre de menus. Gardés de côté : dossiers et étiquettes de réunions, annulation d'écho acoustique.

## v0.4 (2026-11-29)
Récupération des réunions interrompues (plantage, Mac éteint), journal de diagnostic copiable (Réglages › Général › Aide), écoute de l'enregistrement à partir d'une ligne, correction des lignes avec ajout au vocabulaire, retranscription d'une réunion, résumé automatique en fin de réunion, nettoyage léger en français, vocabulaire appliqué aux réunions, position de la pilule, icône dans le Dock, pilule au repos moins active. Non retenus : liste de tâches, dossiers de réunions, annulation d'écho acoustique, raccourci « recoller », indices de vocabulaire pour le modèle, filtre d'alphabet.

## v0.5 (2026-12-02)
Double appui pour la dictée continue, raccourci par défaut ⌥ droite, réglages par défaut revus, accès MCP pour les apps d'IA (Réglages › MCP), interface allégée et taille de l'interface réglable.

## v0.6 (2026-12-07)
Corrections et fiabilité des réunions : crash de l'éditeur de notes corrigé, modèles d'IA à raisonnement (Mistral Large 4…), alertes de réunion (micro coupé puis revenu, disque plein, passages non transcrits, modèle vocal pas prêt), reprise automatique du micro, Mac gardé éveillé pendant les enregistrements et transcriptions, confirmation avant de quitter pendant une réunion, mémoire allégée pour les longues réunions et les fichiers importés, nettoyage des anciennes copies de sécurité.

## v0.6.1 (2026-12-07)
Réunions fusionnées regroupées dans un cadre sous leur fusion ; statistiques gardées (au choix) quand on supprime des dictées ou des réunions, « Ne plus demander », et « Réinitialiser mes statistiques » dans Réglages › Mes données.

## v0.6.2 (2026-12-16)
Modèle d'IA au choix pour chaque tâche (dictées, résumés, questions) et tous les réglages d'IA réunis dans l'onglet « IA et MCP » ; résumés sans « Personne 1 », « Personne 2 » quand on ne connaît pas les noms ; pause d'une réunion pour fermer l'ordinateur et reprendre plus tard.

## v0.6.3 (2026-12-16)
Marquer un moment important pendant une réunion (bouton ou ⌃⌥M), repris par le résumé ; dossiers pour ranger les réunions ; échec du résumé affiché avec « Réessayer » ; pause automatique quand le Mac se met en veille, proposition de reprendre dans la pilule (et rappel après 3 h), pause et reprise dans la barre des menus ; vocabulaire donné à l'IA des résumés.
