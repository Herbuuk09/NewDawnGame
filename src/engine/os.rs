//! Isletim sistemi isleri: Windows dosya / klasor secme penceresi (PowerShell
//! ile, yeni kutuphane yok), Explorer'da klasor acma, konsolsuz komut.
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{channel, Receiver};

/// Konsol penceresi acmadan calisan komut (Windows'ta CREATE_NO_WINDOW)
pub fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Klasoru Explorer'da acar (yoksa once olusturur)
pub fn open_in_explorer(dir: &std::path::Path) -> bool {
    let _ = std::fs::create_dir_all(dir);
    Command::new("explorer").arg(dir).spawn().is_ok()
}

/// Secme penceresinin turu
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    /// .bbmodel dosyasi
    Model,
    /// Klasor
    Folder,
}

/// PowerShell betigi: secilen yolu UTF-8 olarak yazar (iptalde bos)
fn picker_script(kind: Pick) -> String {
    let head = "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
        Add-Type -AssemblyName System.Windows.Forms; \
        $o = New-Object System.Windows.Forms.Form -Property @{TopMost = $true; ShowInTaskbar = $false}; ";
    let body = match kind {
        Pick::Model => {
            "$d = New-Object System.Windows.Forms.OpenFileDialog; \
             $d.Filter = 'Blockbench (*.bbmodel)|*.bbmodel'; \
             if ($d.ShowDialog($o) -eq 'OK') { Write-Output $d.FileName }"
        }
        Pick::Folder => {
            "$d = New-Object System.Windows.Forms.FolderBrowserDialog; \
             if ($d.ShowDialog($o) -eq 'OK') { Write-Output $d.SelectedPath }"
        }
    };
    format!("{head}{body}")
}

/// Secme penceresini arka planda acar (arayuz donmasin). Kanal secilen
/// yolu (iptalde None) bir kez verir.
pub fn spawn_picker(kind: Pick) -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let out = hidden_command("powershell")
            .args(["-NoProfile", "-STA", "-Command", &picker_script(kind)])
            .output();
        let path = out.ok().and_then(|o| parse_picker_output(&o.stdout));
        let _ = tx.send(path);
    });
    rx
}

/// PowerShell ciktisindan yol (BOM ve satir sonlari atilir)
pub fn parse_picker_output(bytes: &[u8]) -> Option<PathBuf> {
    let text = String::from_utf8_lossy(bytes);
    let line = text.trim_start_matches('\u{feff}').lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(PathBuf::from(line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_output_is_trimmed() {
        assert_eq!(parse_picker_output(b"\xEF\xBB\xBFC:\\a b\\x.bbmodel\r\n"), Some(PathBuf::from("C:\\a b\\x.bbmodel")));
        assert_eq!(parse_picker_output("C:\\Kullanıcı\\ş.bbmodel\n".as_bytes()), Some(PathBuf::from("C:\\Kullanıcı\\ş.bbmodel")));
        assert_eq!(parse_picker_output(b"\r\n"), None);
        assert!(picker_script(Pick::Model).contains("bbmodel") && picker_script(Pick::Folder).contains("Folder"));
    }
}
