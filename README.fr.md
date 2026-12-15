# Chope

Télécharge une vidéo ou un son depuis un lien : YouTube, Instagram, X, TikTok, Twitch, Reddit,
Facebook… (plus de 1000 sites, grâce à [yt-dlp](https://github.com/yt-dlp/yt-dlp)).

Pour Windows, Mac, iPhone et iPad (version iOS : voir [ios/README.md](ios/README.md)).

## Utilisation

1. Copie un lien. À l'ouverture, Chope le colle tout seul (sinon : bouton **Coller**).
2. Clique sur **Vidéo** (meilleure qualité, en MP4) ou **Audio (MP3)**.
3. La première fois, Chope te demande où enregistrer les fichiers. Ensuite, il s'en souvient.

Une fois terminé : **Ouvrir** lance le fichier, **Afficher dans le dossier** ouvre l'Explorateur dessus
(sur Mac : **Afficher dans le Finder**).
En cas d'échec, **Réessayer** remet le lien dans le champ.

## Historique

L'onglet **Historique** garde tous les téléchargements réussis (titre, date, lien), même si tu les
retires de la liste ou si tu supprimes le fichier. Pour chacun : **Ouvrir**, **Afficher dans le
dossier** (si le fichier existe encore), **Copier le lien** et **Retélécharger**.
Il est enregistré dans `%APPDATA%\Chope\historique.json` (Mac : `~/Library/Application Support/Chope`).

## Réglages

- **Dossier** : change l'endroit où les fichiers sont enregistrés.
- **Me demander la résolution** : au clic sur Vidéo, Chope affiche les résolutions disponibles
  (4K, 1440p, 1080p…). Désactivé : toujours la meilleure.
- **Format des vidéos** :
  - *Qualité maximale* : le format d'origine du site (souvent AV1 ou VP9 sur YouTube) dans un MP4.
    Fichiers légers, lus par VLC, les navigateurs et les lecteurs récents.
  - *Compatible partout (H.264)* : lisible par tous les appareils et logiciels. Si le site ne propose
    pas d'H.264 dans la résolution voulue (YouTube au-delà de 1080p), Chope convertit la vidéo avec
    la carte graphique NVIDIA (≈ 8× plus vite que la lecture) ou, sur Mac, la puce Apple ; sinon avec
    le processeur. En 4K, les
    fichiers sont environ 3 fois plus lourds.

## Bon à savoir

- Rien ne tourne en arrière-plan : Chope n'existe que quand sa fenêtre est ouverte.
- Le moteur yt-dlp s'installe et se met à jour tout seul (une fois par jour au maximum) dans
  `%LOCALAPPDATA%\Chope\bin` (Mac : `~/Library/Application Support/Chope/bin`). ffmpeg est pris sur
  l'ordinateur s'il est installé (sur Mac, Homebrew compris), sinon téléchargé au même endroit. YouTube exige un moteur JavaScript : Node.js s'il est installé, sinon Deno est téléchargé.
- Un lien de playlist télécharge seulement la vidéo du lien.
- Les contenus réservés aux comptes connectés (comptes Instagram privés, etc.) ne sont pas pris en
  charge.
- Respecte les droits d'auteur : télécharge pour ton usage personnel.

## Pour les développeurs

```
cargo test                                      # tests unitaires
cargo test -- --ignored --test-threads=1        # vrais téléchargements (réseau)
cargo build --release                           # target\release\chope.exe
```

Sur Mac :

```
./scripts/bundle-mac.sh             # target/release/Chope.app
./scripts/bundle-mac.sh --install   # et la copie dans /Applications
```
