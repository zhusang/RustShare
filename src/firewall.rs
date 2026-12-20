#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn current_exe() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let exe = dunce::canonicalize(&exe).unwrap_or(exe);
    Some(exe.to_string_lossy().into_owned())
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn encode_ps_command(script: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(windows)]
fn run_ps(script: &str) -> Option<i32> {
    let encoded = encode_ps_command(script);
    let status = Command::new("powershell.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
            &encoded,
        ])
        .status()
        .ok()?;
    status.code()
}

/// Checks whether Windows Firewall already has an enabled inbound Allow rule
/// for the current executable path.
pub fn allowed() -> bool {
    #[cfg(not(windows))]
    {
        true
    }
    #[cfg(windows)]
    {
        if cfg!(test) {
            return true;
        }
        let Some(exe) = current_exe() else {
            return false;
        };
        let script = format!(
            "$p = {}; \
             $ok = Get-NetFirewallApplicationFilter -Program $p -ErrorAction SilentlyContinue | \
             Get-NetFirewallRule -ErrorAction SilentlyContinue | \
             Where-Object {{ $_.Enabled -eq 'True' -and $_.Direction -eq 'Inbound' -and $_.Action -eq 'Allow' }} | \
             Select-Object -First 1; \
             if ($ok) {{ exit 0 }} else {{ exit 1 }}",
            ps_quote(&exe)
        );
        run_ps(&script) == Some(0)
    }
}

/// Requests UAC elevation to add a Windows Firewall inbound Allow rule
/// for the current executable path (TCP, Private & Public profiles).
pub fn allow() -> Result<(), String> {
    #[cfg(not(windows))]
    {
        Ok(())
    }
    #[cfg(windows)]
    {
        let exe = current_exe().ok_or("无法获取当前程序路径")?;
        let inner = format!(
            "$ErrorActionPreference = 'Stop'; \
             $p = {}; \
             Get-NetFirewallRule -DisplayName 'RustShare' -ErrorAction SilentlyContinue | Remove-NetFirewallRule -ErrorAction SilentlyContinue; \
             New-NetFirewallRule -DisplayName 'RustShare' -Direction Inbound -Program $p -Protocol TCP -Action Allow -Profile Private,Public -Enabled True | Out-Null",
            ps_quote(&exe)
        );
        let inner_b64 = encode_ps_command(&inner);
        let launcher = format!(
            "try {{ \
               $proc = Start-Process -FilePath 'powershell.exe' -ArgumentList '-NoProfile','-NonInteractive','-WindowStyle','Hidden','-EncodedCommand','{inner_b64}' -Verb RunAs -Wait -PassThru; \
               exit $proc.ExitCode \
             }} catch {{ exit 1223 }}"
        );
        match run_ps(&launcher) {
            Some(0) => Ok(()),
            Some(1223) => Err("已取消防火墙授权".into()),
            _ => Err("添加防火墙白名单失败，请手动在 Windows 防火墙中放行 RustShare。".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_powershell_command_as_utf16le_base64() {
        assert_eq!(encode_ps_command("exit 0"), "ZQB4AGkAdAAgADAA");
        assert_eq!(ps_quote("a'b"), "'a''b'");
    }
}
