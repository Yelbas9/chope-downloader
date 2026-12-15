# Chope pour iPhone et iPad

La même Chope que sur PC et Mac : on colle un lien, **Vidéo** ou **Audio**, et c'est téléchargé.
Mêmes réglages (« Me demander la résolution »), même historique, mêmes couleurs.

## Différences avec PC et Mac

- **Fichiers** : dans l'app Fichiers › Sur mon iPhone (ou iPad) › Chope. Pour chaque
  téléchargement : **Ouvrir**, **Partager**, **Photos** (vidéos) et **Fichiers** (ouvre le dossier).
- **Son en M4A** (AAC) et non en MP3 : iOS ne sait pas encoder le MP3. Le M4A se lit partout
  (Musique, Fichiers, PC, Android).
- **Vidéos** : toujours dans un format que l'iPhone lit (H.264 ou HEVC, AV1 sur les appareils qui
  le décodent : iPhone 15 Pro et suivants, iPad à puce M3 ou plus récente, iPad mini A17 Pro). Sur YouTube, c'est 1080p au maximum en H.264,
  et jusqu'à la 4K en AV1 sur ces appareils-là.
- Garder Chope **ouverte** pendant un téléchargement : iOS met l'app en pause peu après qu'on la
  quitte. L'écran ne se verrouille pas tant qu'un téléchargement tourne.

## Depuis le menu Partager (app Raccourcis)

Chope ouvre les liens `chope://video?url=…` et `chope://audio?url=…` et lance aussitôt le
téléchargement. Dans l'app Raccourcis : nouveau raccourci « Chope vidéo », **Afficher dans la
feuille de partage** (types : URL), action **Encoder en URL** l'entrée du raccourci, puis **Ouvrir
les URL** `chope://video?url=` suivi de l'URL encodée. Il apparaît alors dans Partager, depuis
YouTube, Instagram, Safari…

## Comment ça marche

iOS n'autorise ni yt-dlp en programme séparé, ni ffmpeg. Chope embarque donc :

- **Python** pour iOS ([BeeWare Python-Apple-support](https://github.com/beeware/Python-Apple-support))
  qui fait tourner **yt-dlp** dans l'app (`app/chope_ios.py`) ;
- **JavaScriptCore** (le moteur JavaScript d'iOS) pour les défis JavaScript de YouTube, à la place
  de node/deno (fournisseur `javascriptcore` déclaré à yt-dlp) ;
- **AVFoundation** à la place de ffmpeg : il assemble la vidéo et le son téléchargés séparément,
  sans réencoder.

yt-dlp se met à jour tout seul (une fois par jour au maximum) : la nouvelle version est téléchargée
dans les données de l'app et sert au lancement suivant.

## Installer sur un iPhone ou un iPad

Brancher l'appareil au Mac en USB, le déverrouiller (« Se fier » la première fois), puis :

```
./ios/scripts/install-iphone.sh
```

Avant la première fois, remplace `YOUR_TEAM_ID` dans `project.yml` par ton Team ID Apple Developer.
Le script compile, signe avec ce compte et installe sur chaque appareil branché. Il passe par `ideviceinstaller` et non par
Xcode, ce qui marche même quand Xcode ne connaît pas encore la version d'iOS de l'appareil.

- Le profil de signature (ad hoc) couvre les appareils inscrits sur ton compte et expire au bout
  d'un an : relance le script avant pour le renouveler.
- Un appareil jamais branché : Réglages › Confidentialité et sécurité › **Mode développeur**, puis
  l'ouvrir une fois dans Xcode (fenêtre Devices) pour l'inscrire sur le compte.

Pour travailler dans Xcode : `cd ios && ./scripts/fetch-deps.sh && xcodegen && open Chope.xcodeproj`
(XcodeGen : `brew install xcodegen`).

## Tests

```
python3 ios/tests/test_chope_ios.py     # yt-dlp côté Python sur le Mac (réseau ; node remplace JavaScriptCore)
```
