use crate::models::{AppleNotesStatus, Note};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::process::Command;

pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn plaintext_to_apple_html(content: &str) -> String {
    let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
    if normalized.trim().is_empty() {
        return "<div><b>DeskNote</b></div>".to_string();
    }

    let mut html = String::with_capacity(normalized.len() + 64);
    for (idx, line) in normalized.split('\n').enumerate() {
        if idx == 0 {
            if line.trim().is_empty() {
                html.push_str("<div><b>DeskNote</b></div>");
            } else {
                html.push_str(&format!("<div><b>{}</b></div>", escape_html(line)));
            }
        } else if line.is_empty() {
            html.push_str("<div><br></div>");
        } else {
            html.push_str(&format!("<div>{}</div>", escape_html(line)));
        }
    }
    html
}

pub fn normalize_apple_plaintext(plaintext: &str) -> String {
    let normalized = plaintext.replace("\r\n", "\n").replace('\r', "\n");
    normalized.trim_end_matches('\n').to_string()
}

#[derive(Debug, Deserialize)]
struct JxaCheckResponse {
    ok: bool,
    folder_exists: bool,
    account_name: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct JxaPushRequest<'a> {
    folder: &'a str,
    apple_note_id: Option<&'a str>,
    body_html: String,
}

#[derive(Debug, Deserialize)]
struct JxaPushResponse {
    ok: bool,
    apple_note_id: Option<String>,
    modified_at: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct JxaListRequest<'a> {
    folder: &'a str,
}

#[derive(Debug, Deserialize)]
pub struct RemoteAppleNote {
    pub id: String,
    pub plaintext: String,
    pub modified_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct JxaListResponse {
    ok: bool,
    notes: Vec<RemoteAppleNote>,
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct JxaDeleteRequest<'a> {
    folder: &'a str,
    apple_note_id: &'a str,
}

#[derive(Debug, Deserialize)]
struct JxaDeleteResponse {
    ok: bool,
    #[allow(dead_code)]
    deleted: bool,
    error: Option<String>,
}

const JXA_HELPERS: &str = r#"
function getTargetAccount(app) {
  const accounts = app.accounts();
  for (let i = 0; i < accounts.length; i++) {
    const name = String(accounts[i].name() || '');
    if (name.toLowerCase().indexOf('icloud') !== -1) {
      return accounts[i];
    }
  }
  return accounts.length > 0 ? accounts[0] : null;
}

function findFolder(account, folderName) {
  const folders = account.folders();
  for (let i = 0; i < folders.length; i++) {
    if (String(folders[i].name()) === folderName) {
      return folders[i];
    }
  }
  return null;
}

function getOrCreateFolder(app, account, folderName) {
  let folder = findFolder(account, folderName);
  if (folder) return folder;
  const created = app.Folder({ name: folderName });
  account.folders.push(created);
  folder = findFolder(account, folderName);
  return folder || created;
}
"#;

async fn run_jxa(script: &str, payload_json: &str) -> Result<String, (bool, String)> {
    let output = Command::new("osascript")
        .args(["-l", "JavaScript", "-e", script, "--", payload_json])
        .output()
        .await
        .map_err(|e| (false, format!("Failed to invoke osascript: {e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if !output.status.success() {
        let is_perm_denied = stderr.contains("-1743")
            || stderr.contains("Not authorized")
            || stderr.contains("not permitted");
        let msg = if stderr.is_empty() {
            format!("osascript exited with status {}", output.status)
        } else {
            stderr
        };
        return Err((is_perm_denied, msg));
    }

    Ok(stdout)
}

pub async fn check_access(folder_name: &str) -> AppleNotesStatus {
    let script = format!(
        r#"{JXA_HELPERS}
function run(argv) {{
  try {{
    const req = JSON.parse(argv[0]);
    const app = Application('Notes');
    const account = getTargetAccount(app);
    if (!account) {{
      return JSON.stringify({{ ok: false, folder_exists: false, error: 'No Apple Notes account found' }});
    }}
    const folder = findFolder(account, req.folder);
    return JSON.stringify({{
      ok: true,
      folder_exists: !!folder,
      account_name: String(account.name() || 'Notes')
    }});
  }} catch (e) {{
    return JSON.stringify({{ ok: false, folder_exists: false, error: String(e) }});
  }}
}}"#
    );

    let payload = serde_json::json!({ "folder": folder_name }).to_string();
    match run_jxa(&script, &payload).await {
        Ok(stdout) => match serde_json::from_str::<JxaCheckResponse>(&stdout) {
            Ok(resp) if resp.ok => AppleNotesStatus {
                ready: true,
                permission_denied: false,
                folder_exists: resp.folder_exists,
                message: format!(
                    "Connected to Apple Notes ({})",
                    resp.account_name.unwrap_or_else(|| "Default".to_string())
                ),
            },
            Ok(resp) => {
                let err = resp.error.unwrap_or_else(|| "Unknown error".to_string());
                let denied = err.contains("-1743") || err.contains("Not authorized");
                AppleNotesStatus {
                    ready: false,
                    permission_denied: denied,
                    folder_exists: false,
                    message: err,
                }
            }
            Err(e) => AppleNotesStatus {
                ready: false,
                permission_denied: false,
                folder_exists: false,
                message: format!("Invalid response from Apple Notes: {e}"),
            },
        },
        Err((denied, msg)) => AppleNotesStatus {
            ready: false,
            permission_denied: denied,
            folder_exists: false,
            message: if denied {
                "macOS Automation permission required for Apple Notes. Open System Settings -> Privacy & Security -> Automation.".to_string()
            } else {
                msg
            },
        },
    }
}

pub async fn push_note(
    note: &Note,
    folder_name: &str,
) -> Result<(String, DateTime<Utc>), String> {
    let script = format!(
        r#"{JXA_HELPERS}
function run(argv) {{
  try {{
    const req = JSON.parse(argv[0]);
    const app = Application('Notes');
    const account = getTargetAccount(app);
    if (!account) {{
      return JSON.stringify({{ ok: false, error: 'No Apple Notes account found' }});
    }}
    const folder = getOrCreateFolder(app, account, req.folder);
    let target = null;
    if (req.apple_note_id) {{
      const notes = folder.notes();
      for (let i = 0; i < notes.length; i++) {{
        if (String(notes[i].id()) === req.apple_note_id) {{
          target = notes[i];
          break;
        }}
      }}
    }}
    if (target) {{
      target.body = req.body_html;
    }} else {{
      const created = app.Note({{ body: req.body_html }});
      folder.notes.push(created);
      const notes = folder.notes();
      target = notes.length > 0 ? notes[0] : created;
    }}
    const modDate = target.modificationDate();
    return JSON.stringify({{
      ok: true,
      apple_note_id: String(target.id()),
      modified_at: modDate ? new Date(modDate).toISOString() : new Date().toISOString()
    }});
  }} catch (e) {{
    return JSON.stringify({{ ok: false, error: String(e) }});
  }}
}}"#
    );

    let req = JxaPushRequest {
        folder: folder_name,
        apple_note_id: note.apple_note_id.as_deref(),
        body_html: plaintext_to_apple_html(&note.content),
    };
    let payload = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    let stdout = run_jxa(&script, &payload).await.map_err(|(denied, msg)| {
        if denied {
            "Apple Notes Automation permission denied. Enable DeskNote in System Settings -> Privacy & Security -> Automation.".to_string()
        } else {
            msg
        }
    })?;

    let resp: JxaPushResponse = serde_json::from_str(&stdout)
        .map_err(|e| format!("Failed to parse Apple Notes push response: {e}"))?;

    if !resp.ok {
        return Err(resp.error.unwrap_or_else(|| "Apple Notes push failed".to_string()));
    }

    let id = resp
        .apple_note_id
        .ok_or_else(|| "Apple Notes did not return a note id".to_string())?;
    let synced_at = resp
        .modified_at
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(Utc::now);

    Ok((id, synced_at))
}

pub async fn list_folder_notes(folder_name: &str) -> Result<Vec<RemoteAppleNote>, String> {
    let script = format!(
        r#"{JXA_HELPERS}
function run(argv) {{
  try {{
    const req = JSON.parse(argv[0]);
    const app = Application('Notes');
    const account = getTargetAccount(app);
    if (!account) {{
      return JSON.stringify({{ ok: false, notes: [], error: 'No Apple Notes account found' }});
    }}
    const folder = findFolder(account, req.folder);
    if (!folder) {{
      return JSON.stringify({{ ok: true, notes: [] }});
    }}
    const notes = folder.notes();
    const out = [];
    for (let i = 0; i < notes.length; i++) {{
      const n = notes[i];
      const modDate = n.modificationDate();
      out.push({{
        id: String(n.id()),
        plaintext: String(n.plaintext() || ''),
        modified_at: modDate ? new Date(modDate).toISOString() : null
      }});
    }}
    return JSON.stringify({{ ok: true, notes: out }});
  }} catch (e) {{
    return JSON.stringify({{ ok: false, notes: [], error: String(e) }});
  }}
}}"#
    );

    let payload = serde_json::to_string(&JxaListRequest { folder: folder_name })
        .map_err(|e| e.to_string())?;
    let stdout = run_jxa(&script, &payload).await.map_err(|(denied, msg)| {
        if denied {
            "Apple Notes Automation permission denied.".to_string()
        } else {
            msg
        }
    })?;

    let resp: JxaListResponse = serde_json::from_str(&stdout)
        .map_err(|e| format!("Failed to parse Apple Notes list response: {e}"))?;

    if !resp.ok {
        return Err(resp
            .error
            .unwrap_or_else(|| "Failed to list Apple Notes".to_string()));
    }

    Ok(resp.notes)
}

pub async fn delete_apple_note(folder_name: &str, apple_note_id: &str) -> Result<(), String> {
    let script = format!(
        r#"{JXA_HELPERS}
function run(argv) {{
  try {{
    const req = JSON.parse(argv[0]);
    const app = Application('Notes');
    const account = getTargetAccount(app);
    if (!account) {{
      return JSON.stringify({{ ok: true, deleted: false }});
    }}
    const folder = findFolder(account, req.folder);
    if (!folder) {{
      return JSON.stringify({{ ok: true, deleted: false }});
    }}
    const notes = folder.notes();
    for (let i = 0; i < notes.length; i++) {{
      if (String(notes[i].id()) === req.apple_note_id) {{
        app.delete(notes[i]);
        return JSON.stringify({{ ok: true, deleted: true }});
      }}
    }}
    return JSON.stringify({{ ok: true, deleted: false }});
  }} catch (e) {{
    return JSON.stringify({{ ok: false, deleted: false, error: String(e) }});
  }}
}}"#
    );

    let payload = serde_json::to_string(&JxaDeleteRequest {
        folder: folder_name,
        apple_note_id,
    })
    .map_err(|e| e.to_string())?;

    let stdout = run_jxa(&script, &payload)
        .await
        .map_err(|(_, msg)| msg)?;

    let resp: JxaDeleteResponse = serde_json::from_str(&stdout)
        .map_err(|e| format!("Failed to parse Apple Notes delete response: {e}"))?;
    if !resp.ok {
        return Err(resp
            .error
            .unwrap_or_else(|| "Failed to delete Apple Note".to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_plaintext_to_safe_apple_html() {
        let html = plaintext_to_apple_html("Việc cần làm <hôm nay> & \"mai\"\n\n- Gửi báo cáo");
        assert_eq!(
            html,
            "<div><b>Việc cần làm &lt;hôm nay&gt; &amp; &quot;mai&quot;</b></div><div><br></div><div>- Gửi báo cáo</div>"
        );
    }

    #[test]
    fn handles_empty_note_html() {
        assert_eq!(plaintext_to_apple_html("   \n  "), "<div><b>DeskNote</b></div>");
    }

    #[test]
    fn normalizes_apple_plaintext_line_endings() {
        assert_eq!(
            normalize_apple_plaintext("Tiêu đề\r\nDòng 2\rDòng 3\n\n"),
            "Tiêu đề\nDòng 2\nDòng 3"
        );
    }
}
