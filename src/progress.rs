//! Lecture des lignes de progression de yt-dlp et de ffmpeg.

/// Ce que yt-dlp nous dit pendant le travail.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// Pourcentage (0..100), vitesse, temps restant (textes de yt-dlp).
    Download { percent: f32, speed: String, eta: String },
    /// Fichier final écrit.
    File(String),
    /// Titre de la vidéo.
    Title(String),
    /// Autre ligne (ignorée).
    Other,
}

/// Gabarit passé à `--progress-template`.
pub const PROGRESS_TEMPLATE: &str = "download:PROG|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s";
/// Gabarit passé à `--print after_move:`.
pub const FILE_TEMPLATE: &str = "after_move:FILE|%(filepath)s";
/// Gabarit passé à `--print before_dl:`.
pub const TITLE_TEMPLATE: &str = "before_dl:TITLE|%(title)s";

fn clean(s: &str) -> String {
    let s = s.trim();
    if s.is_empty() || s.contains("N/A") || s.starts_with("Unknown") { String::new() } else { s.to_string() }
}

pub fn parse_line(line: &str) -> Line {
    let line = line.trim_end_matches(['\r', '\n']);
    if let Some(rest) = line.strip_prefix("FILE|") {
        return Line::File(rest.trim().to_string());
    }
    if let Some(rest) = line.strip_prefix("TITLE|") {
        return Line::Title(rest.trim().to_string());
    }
    if let Some(rest) = line.strip_prefix("PROG|") {
        let mut parts = rest.split('|');
        let percent = parts
            .next()
            .and_then(|p| p.trim().trim_end_matches('%').parse::<f32>().ok())
            .unwrap_or(0.0);
        let speed = clean(parts.next().unwrap_or(""));
        let eta = clean(parts.next().unwrap_or(""));
        return Line::Download { percent, speed, eta };
    }
    Line::Other
}

/// Lit des lignes sans jamais s'arrêter sur un caractère invalide (les octets
/// non UTF-8 sont remplacés). S'arrêter ferait échouer l'outil qui écrit.
pub fn for_each_line(reader: impl std::io::Read, mut f: impl FnMut(String)) {
    use std::io::BufRead;
    let mut r = std::io::BufReader::new(reader);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match r.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => f(String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string()),
        }
    }
}

/// Avancement d'une conversion ffmpeg (`-progress pipe:1`) entre 0 et 1.
pub fn ffmpeg_fraction(line: &str, duration_s: f64) -> Option<f32> {
    let us: f64 = line.strip_prefix("out_time_us=")?.trim().parse().ok()?;
    if duration_s <= 0.0 {
        return None;
    }
    Some(((us / 1_000_000.0) / duration_s).clamp(0.0, 1.0) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_download_progress() {
        assert_eq!(
            parse_line("PROG| 42.3%|  5.20MiB/s|00:12"),
            Line::Download { percent: 42.3, speed: "5.20MiB/s".into(), eta: "00:12".into() }
        );
    }

    #[test]
    fn parses_unknown_values() {
        // yt-dlp écrit « N/A » ou « Unknown » quand il ne sait pas.
        assert_eq!(
            parse_line("PROG|  N/A|Unknown B/s|Unknown"),
            Line::Download { percent: 0.0, speed: String::new(), eta: String::new() }
        );
    }

    #[test]
    fn parses_final_file_with_accents() {
        assert_eq!(parse_line("FILE|C:\\Vidéos\\Été [x].mp4"), Line::File("C:\\Vidéos\\Été [x].mp4".into()));
    }

    #[test]
    fn parses_title() {
        assert_eq!(parse_line("TITLE|Mon clip — été"), Line::Title("Mon clip — été".into()));
    }

    #[test]
    fn reading_survives_non_utf8_bytes() {
        // « reçoit » écrit en Windows-1252 (0xE7), puis une ligne normale :
        // la lecture ne doit pas s'arrêter au caractère invalide.
        let data: &[u8] = b"TITLE|Michou re\xE7oit GTA VI ???\r\nFILE|C:\\x.mp4\n";
        let mut lines = Vec::new();
        for_each_line(data, |l| lines.push(l));
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("TITLE|Michou re"));
        assert_eq!(lines[1], "FILE|C:\\x.mp4");
    }

    #[test]
    fn other_lines_are_ignored() {
        assert_eq!(parse_line("[youtube] Extracting URL"), Line::Other);
    }

    #[test]
    fn ffmpeg_time_to_fraction() {
        assert_eq!(ffmpeg_fraction("out_time_us=30000000", 60.0), Some(0.5));
        assert_eq!(ffmpeg_fraction("out_time_us=90000000", 60.0), Some(1.0));
        assert_eq!(ffmpeg_fraction("out_time_us=N/A", 60.0), None);
        assert_eq!(ffmpeg_fraction("progress=continue", 60.0), None);
    }
}
