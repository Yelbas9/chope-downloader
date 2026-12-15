//! Analyse de la réponse `yt-dlp -J` et choix du format à télécharger.

use serde::Deserialize;

#[derive(Deserialize, Debug, Clone)]
pub struct VideoInfo {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub formats: Vec<Fmt>,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct Fmt {
    #[serde(default)]
    pub format_id: String,
    #[serde(default)]
    pub ext: String,
    pub height: Option<u32>,
    #[serde(default)]
    pub vcodec: Option<String>,
    #[serde(default)]
    pub acodec: Option<String>,
}

/// Ce que l'on demande à yt-dlp, et s'il faut convertir en H.264 ensuite.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub selector: String,
    pub reencode_h264: bool,
}

pub fn parse_info(json: &str) -> Result<VideoInfo, String> {
    serde_json::from_str(json).map_err(|e| format!("Réponse illisible : {e}"))
}

fn has_video(f: &Fmt) -> bool {
    f.height.is_some() && f.vcodec.as_deref().is_some_and(|v| v != "none")
}

fn is_h264(f: &Fmt) -> bool {
    f.vcodec.as_deref().is_some_and(|v| v.starts_with("avc1") || v.starts_with("h264"))
}

/// Résolutions vidéo disponibles, sans doublon, de la plus haute à la plus basse.
pub fn heights(info: &VideoInfo) -> Vec<u32> {
    let mut h: Vec<u32> = info.formats.iter().filter(|f| has_video(f)).filter_map(|f| f.height).collect();
    h.sort_unstable_by(|a, b| b.cmp(a));
    h.dedup();
    h
}

fn limited(h: u32) -> String {
    format!("bv*[height<={h}]+ba/b[height<={h}]")
}

/// Choisit le format : `target` = résolution demandée (None = la meilleure),
/// `compat` = vidéo H.264 lisible partout.
pub fn video_plan(info: &VideoInfo, target: Option<u32>, compat: bool) -> Plan {
    if !compat {
        let selector = target.map(limited).unwrap_or_else(|| "bv*+ba/b".into());
        return Plan { selector, reencode_h264: false };
    }
    let Some(h) = target.or_else(|| heights(info).first().copied()) else {
        return Plan { selector: "bv*+ba/b".into(), reencode_h264: true };
    };
    let native = info.formats.iter().any(|f| has_video(f) && f.height == Some(h) && is_h264(f));
    if native {
        Plan {
            selector: format!("bv*[height={h}][vcodec^=avc1]+ba[ext=m4a]/bv*[height={h}][vcodec^=avc1]+ba"),
            reencode_h264: false,
        }
    } else {
        Plan { selector: limited(h), reencode_h264: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BBB: &str = include_str!("../tests/fixtures/youtube_bbb.json");

    #[test]
    fn parse_real_youtube_info() {
        let i = parse_info(BBB).unwrap();
        assert!(i.title.starts_with("Big Buck Bunny"));
        assert!(i.formats.len() > 30);
    }

    #[test]
    fn heights_are_unique_and_descending() {
        let i = parse_info(BBB).unwrap();
        let h = heights(&i);
        assert_eq!(&h[..4], &[2160, 1440, 1080, 720]);
        assert!(h.windows(2).all(|w| w[0] > w[1]));
    }

    #[test]
    fn quality_auto_takes_best() {
        let i = parse_info(BBB).unwrap();
        assert_eq!(video_plan(&i, None, false), Plan { selector: "bv*+ba/b".into(), reencode_h264: false });
    }

    #[test]
    fn quality_with_height_limits_it() {
        let i = parse_info(BBB).unwrap();
        assert_eq!(video_plan(&i, Some(1080), false).selector, "bv*[height<=1080]+ba/b[height<=1080]");
    }

    #[test]
    fn compat_uses_native_h264_when_available() {
        let i = parse_info(BBB).unwrap();
        let p = video_plan(&i, Some(1080), true);
        assert!(!p.reencode_h264);
        assert_eq!(p.selector, "bv*[height=1080][vcodec^=avc1]+ba[ext=m4a]/bv*[height=1080][vcodec^=avc1]+ba");
    }

    #[test]
    fn compat_at_4k_needs_reencode() {
        // YouTube ne propose pas d'H.264 en 2160p : on télécharge le meilleur puis on convertit.
        let i = parse_info(BBB).unwrap();
        let p = video_plan(&i, None, true);
        assert!(p.reencode_h264);
        assert_eq!(p.selector, "bv*[height<=2160]+ba/b[height<=2160]");
    }

    #[test]
    fn compat_without_format_list_reencodes_best() {
        // Certains sites ne détaillent pas leurs formats.
        let i = VideoInfo { title: "x".into(), duration: None, formats: vec![] };
        assert_eq!(video_plan(&i, None, true), Plan { selector: "bv*+ba/b".into(), reencode_h264: true });
    }

    #[test]
    fn parse_garbage_is_error() {
        assert!(parse_info("pas du json").is_err());
    }
}
