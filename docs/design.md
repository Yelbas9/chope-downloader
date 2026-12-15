# Chope — conception

Date : 2026-11-09

## Intention

Remplacer les sites du type « YouTube2MP4 », « X2MP4 », « Instagram2MP4 » par une seule
application Windows : on colle n'importe quel lien (YouTube, Instagram, X, TikTok, Twitch,
Reddit, Facebook… tout ce que yt-dlp prend en charge) et on télécharge en un clic.

## Comportement (validé avec l'utilisateur)

- Un champ pour le lien, deux boutons : **Vidéo** et **Audio**.
- Vidéo : meilleure résolution disponible + meilleur son, par défaut.
- Audio : MP3, meilleure qualité.
- Dossier de destination demandé au **premier** téléchargement, puis mémorisé ; modifiable
  dans les réglages.
- Réglage « Me demander la résolution » (désactivé par défaut) : la liste des résolutions
  disponibles s'affiche au clic sur Vidéo.
- Réglage « Format vidéo » :
  - **Qualité maximale** (défaut) : codecs d'origine (AV1/VP9/H.264), conteneur MP4.
  - **Compatible partout (H.264)** : prend l'H.264 du site s'il existe à la résolution
    voulue ; sinon télécharge le meilleur et convertit en H.264 avec la carte graphique
    (NVENC), repli sur le processeur (libx264).
- Rien ne tourne en arrière-plan une fois la fenêtre fermée.
- Même style visuel que FondAnimé (sombre, accent bleu).

## Choix de l'assistant

- Rust + eframe/egui (comme FondAnimé), moteur **yt-dlp** + **ffmpeg**.
- yt-dlp téléchargé et mis à jour automatiquement (au plus une fois par jour) dans
  `%LOCALAPPDATA%\Chope\bin` ; ffmpeg pris dans le PATH, sinon téléchargé au même endroit.
- Moteur JavaScript exigé par YouTube : Node.js s'il est installé, sinon Deno téléchargé.
- Liens de playlist : seule la vidéo du lien est téléchargée (`--no-playlist`).
- Plusieurs téléchargements possibles en même temps, liste de la session (pas d'historique
  conservé).
- Contenus nécessitant une connexion (comptes privés) : message clair, non pris en charge
  dans cette version.
