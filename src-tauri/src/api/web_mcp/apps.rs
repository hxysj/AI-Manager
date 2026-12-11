use super::{
    project_files,
    tools::{number, Arguments, Target, ToolResult, INVALID},
    workflow_tools,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    io::{Cursor, Read},
    path::Path,
};
use zip::ZipArchive;

pub(super) const MCP_APP_MIME: &str = "text/html;profile=mcp-app";
pub(super) const URI_WORKBENCH: &str = "ui://ai-manager-web-mcp/workbench/v1";
pub(super) const URI_WORK_RESULT: &str = "ui://ai-manager-web-mcp/work-result/v1";
pub(super) const URI_GOAL_PLAN: &str = "ui://ai-manager-web-mcp/goal-plan/v1";
pub(super) const URI_PDF: &str = "ui://ai-manager-web-mcp/pdf/v1";
pub(super) const URI_DOCX: &str = "ui://ai-manager-web-mcp/docx/v1";
pub(super) const URI_SPREADSHEET: &str = "ui://ai-manager-web-mcp/spreadsheet/v1";
pub(super) const URI_COMPUTER: &str = "ui://ai-manager-web-mcp/computer/v1";

pub(super) fn resource_uri_for_tool(tool: &str) -> Option<&'static str> {
    match tool {
        "open_workbench" => Some(URI_WORKBENCH),
        "present_work_result" => Some(URI_WORK_RESULT),
        "present_goal_plan" => Some(URI_GOAL_PLAN),
        "present_pdf" => Some(URI_PDF),
        "present_docx" => Some(URI_DOCX),
        "present_spreadsheet" => Some(URI_SPREADSHEET),
        "present_computer" => Some(URI_COMPUTER),
        _ => None,
    }
}

pub(super) fn list_resources() -> Value {
    json!({
        "resources": [
            { "uri": URI_WORKBENCH, "name": "Web MCP Workbench", "mimeType": MCP_APP_MIME, "description": "AI Manager Web MCP 工作区总览面板" },
            { "uri": URI_WORK_RESULT, "name": "Web MCP Work Result", "mimeType": MCP_APP_MIME, "description": "任务结果、变更文件与差异展示卡片" },
            { "uri": URI_GOAL_PLAN, "name": "Web MCP Goal Plan", "mimeType": MCP_APP_MIME, "description": "持久化目标与里程碑进度卡片" },
            { "uri": URI_PDF, "name": "Web MCP PDF", "mimeType": MCP_APP_MIME, "description": "只读 PDF 项目文档预览卡片" },
            { "uri": URI_DOCX, "name": "Web MCP DOCX", "mimeType": MCP_APP_MIME, "description": "只读 DOCX 文档内容预览卡片" },
            { "uri": URI_SPREADSHEET, "name": "Web MCP Spreadsheet", "mimeType": MCP_APP_MIME, "description": "CSV/TSV/XLSX 表格预览卡片" },
            { "uri": URI_COMPUTER, "name": "Web MCP Computer", "mimeType": MCP_APP_MIME, "description": "本机桌面截图与窗口状态预览卡片" }
        ]
    })
}

pub(super) fn read_resource(uri: &str) -> Option<Value> {
    let (title, kind) = match uri {
        URI_WORKBENCH => ("Web MCP Workbench", "workbench"),
        URI_WORK_RESULT => ("Web MCP Work Result", "work-result"),
        URI_GOAL_PLAN => ("Web MCP Goal Plan", "goal-plan"),
        URI_PDF => ("Web MCP PDF", "pdf"),
        URI_DOCX => ("Web MCP DOCX", "docx"),
        URI_SPREADSHEET => ("Web MCP Spreadsheet", "spreadsheet"),
        URI_COMPUTER => ("Web MCP Computer", "computer"),
        _ => return None,
    };
    let html = render_app_html(title, kind);
    Some(json!({
        "contents": [{
            "uri": uri,
            "mimeType": MCP_APP_MIME,
            "text": html,
            "_meta": {
                "ui": {
                    "prefersBorder": true,
                    "csp": { "connectDomains": [], "resourceDomains": ["data:", "blob:"] }
                }
            }
        }]
    }))
}

fn render_app_html(title: &str, kind: &str) -> String {
    format!(
        r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title>
<style>
:root{{--bg:#fff;--fg:#111827;--muted:#6b7280;--line:#e5e7eb;--soft:#f9fafb;--accent:#2563eb}}
*{{box-sizing:border-box}}body{{margin:0;padding:16px;font:14px/1.55 system-ui,-apple-system,sans-serif;background:var(--bg);color:var(--fg)}}
.hdr{{display:flex;align-items:center;justify-content:space-between;padding-bottom:10px;border-bottom:1px solid var(--line);margin-bottom:12px}}
.hdr h1{{margin:0;font-size:15px;font-weight:600}}.badge{{font-size:12px;color:var(--accent);background:#eff6ff;padding:2px 8px;border-radius:999px}}
.card{{background:var(--soft);border:1px solid var(--line);border-radius:10px;padding:12px;margin-bottom:10px}}
pre{{margin:0;overflow:auto;font:12px/1.5 ui-monospace,Consolas,monospace;white-space:pre-wrap;word-break:break-word}}
table{{width:100%;border-collapse:collapse;font-size:12px}}th,td{{border:1px solid var(--line);padding:6px 8px;text-align:left}}th{{background:#f3f4f6}}
img{{max-width:100%;border-radius:8px;border:1px solid var(--line)}}
.muted{{color:var(--muted);font-size:12px}}
</style></head><body>
<div class="hdr"><h1>{title}</h1><span class="badge">AI Manager Web MCP</span></div>
<div id="root"><p class="muted">正在等待工具结果数据…</p></div>
<script>
const KIND="{kind}";
const root=document.getElementById("root");
function esc(s){{return String(s??"").replace(/[&<>"']/g,c=>({{"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}}[c]))}}
function render(data){{
  if(!data){{return;}}
  const d=data.structuredContent||data;
  if(KIND==="computer"&&d.image_base64){{
    root.innerHTML=`<div class="card"><img src="data:image/png;base64,${{d.image_base64}}" alt="Desktop"/></div><p class="muted">尺寸: ${{esc(d.width)}}×${{esc(d.height)}}</p>`;
    return;
  }}
  if(KIND==="pdf"&&d.base64){{
    root.innerHTML=`<div class="card"><p><strong>${{esc(d.path)}}</strong> (${{esc(d.size)}} bytes)</p><iframe style="width:100%;height:520px;border:0" src="data:application/pdf;base64,${{d.base64}}"></iframe></div>`;
    return;
  }}
  if(KIND==="spreadsheet"&&Array.isArray(d.rows)){{
    const head=(d.rows[0]||[]).map(c=>`<th>${{esc(c)}}</th>`).join("");
    const body=d.rows.slice(1).map(r=>`<tr>${{r.map(c=>`<td>${{esc(c)}}</td>`).join("")}}</tr>`).join("");
    root.innerHTML=`<div class="card"><p><strong>${{esc(d.path)}}</strong> (${{d.rows.length}} 行)</p><div style="overflow:auto"><table><thead><tr>${{head}}</tr></thead><tbody>${{body}}</tbody></table></div></div>`;
    return;
  }}
  if(KIND==="docx"&&Array.isArray(d.paragraphs)){{
    root.innerHTML=`<div class="card"><p><strong>${{esc(d.path)}}</strong></p>${{d.paragraphs.map(p=>`<p>${{esc(p)}}</p>`).join("")}}</div>`;
    return;
  }}
  root.innerHTML=`<div class="card"><pre>${{esc(JSON.stringify(d,null,2))}}</pre></div>`;
}}
window.addEventListener("message",ev=>{{
  const msg=ev.data;if(!msg||typeof msg!=="object")return;
  if(msg.method==="ui/notifications/tool-result"&&msg.params)render(msg.params);
  if(msg.result)render(msg.result);
}});
try{{window.parent.postMessage({{jsonrpc:"2.0",id:1,method:"ui/initialize",params:{{appInfo:{{name:"ai-manager-web-mcp",version:"1.0.0"}}}}}},"*");}}catch{{}}
</script></body></html>"#
    )
}

pub(super) fn present_pdf(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let path = args.get("path").and_then(Value::as_str).ok_or(INVALID)?;
    let bytes = project_files::read_bytes(target.root, path, 4 * 1024 * 1024)
        .map_err(|_| ("failed", "无法读取 PDF 文件或文件超过 4 MiB"))?;
    Ok(json!({
        "project": target.id,
        "path": path,
        "size": bytes.len(),
        "mimeType": "application/pdf",
        "base64": STANDARD.encode(&bytes)
    }))
}

pub(super) fn present_docx(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let path = args.get("path").and_then(Value::as_str).ok_or(INVALID)?;
    let max_paragraphs = number(args.get("max_paragraphs"), 200).clamp(1, 1000);
    let bytes = project_files::read_bytes(target.root, path, 8 * 1024 * 1024)
        .map_err(|_| ("failed", "无法读取 DOCX 文件或文件超过 8 MiB"))?;
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| ("invalid", "目标文件不是有效的 DOCX 压缩包"))?;
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .map_err(|_| ("invalid", "DOCX 缺少 word/document.xml"))?
        .read_to_string(&mut xml)
        .map_err(|_| ("failed", "读取 DOCX 内容失败"))?;

    let mut paragraphs = Vec::new();
    for para in xml.split("</w:p>") {
        let mut text = String::new();
        let mut rest = para;
        while let Some(idx) = rest.find("<w:t") {
            rest = &rest[idx + 4..];
            let Some(gt) = rest.find('>') else { break; };
            rest = &rest[gt + 1..];
            let Some(end) = rest.find("</w:t>") else { break; };
            text.push_str(&unescape_xml(&rest[..end]));
            rest = &rest[end + 6..];
        }
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            paragraphs.push(trimmed.to_owned());
            if paragraphs.len() >= max_paragraphs {
                break;
            }
        }
    }
    Ok(json!({
        "project": target.id,
        "path": path,
        "paragraph_count": paragraphs.len(),
        "paragraphs": paragraphs
    }))
}

pub(super) fn present_spreadsheet(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let path = args.get("path").and_then(Value::as_str).ok_or(INVALID)?;
    let max_rows = number(args.get("max_rows"), 100).clamp(1, 500);
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".xlsx") {
        let bytes = project_files::read_bytes(target.root, path, 8 * 1024 * 1024)
            .map_err(|_| ("failed", "无法读取 XLSX 文件或文件超过 8 MiB"))?;
        let rows = parse_xlsx_first_sheet(bytes, max_rows)?;
        return Ok(json!({
            "project": target.id,
            "path": path,
            "format": "xlsx",
            "row_count": rows.len(),
            "rows": rows
        }));
    }
    let delim = if lower.ends_with(".tsv") { '\t' } else { ',' };
    let bytes = project_files::read_bytes(target.root, path, 4 * 1024 * 1024)
        .map_err(|_| ("failed", "无法读取表格文件或文件超过 4 MiB"))?;
    let text = String::from_utf8_lossy(&bytes);
    let rows: Vec<Vec<String>> = text
        .lines()
        .take(max_rows)
        .map(|line| split_delimited_line(line, delim))
        .collect();
    Ok(json!({
        "project": target.id,
        "path": path,
        "format": if delim == '\t' { "tsv" } else { "csv" },
        "row_count": rows.len(),
        "rows": rows
    }))
}

fn split_delimited_line(line: &str, delim: char) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                cur.push('"');
                chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        } else if c == delim && !in_quotes {
            cells.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    cells.push(cur);
    cells
}

fn parse_xlsx_first_sheet(bytes: Vec<u8>, max_rows: usize) -> Result<Vec<Vec<String>>, (&'static str, &'static str)> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| ("invalid", "目标文件不是有效的 XLSX 压缩包"))?;
    let mut shared = Vec::new();
    if let Ok(mut f) = archive.by_name("xl/sharedStrings.xml") {
        let mut xml = String::new();
        if f.read_to_string(&mut xml).is_ok() {
            for si in xml.split("</si>") {
                let mut val = String::new();
                let mut rest = si;
                while let Some(i) = rest.find("<t") {
                    rest = &rest[i + 2..];
                    let Some(gt) = rest.find('>') else { break; };
                    rest = &rest[gt + 1..];
                    let Some(end) = rest.find("</t>") else { break; };
                    val.push_str(&unescape_xml(&rest[..end]));
                    rest = &rest[end + 4..];
                }
                if si.contains("<si") {
                    shared.push(val);
                }
            }
        }
    }
    let mut sheet_xml = String::new();
    archive
        .by_name("xl/worksheets/sheet1.xml")
        .map_err(|_| ("invalid", "XLSX 缺少 sheet1.xml"))?
        .read_to_string(&mut sheet_xml)
        .map_err(|_| ("failed", "读取 XLSX 工作表失败"))?;

    let mut rows = Vec::new();
    for row_chunk in sheet_xml.split("<row").skip(1) {
        let row_body = row_chunk.split("</row>").next().unwrap_or("");
        let mut cells = Vec::new();
        for cell in row_body.split("<c ").skip(1) {
            let is_shared = cell.split('>').next().unwrap_or("").contains("t=\"s\"");
            let val = if let Some(s) = cell.find("<v>").and_then(|i| {
                let rest = &cell[i + 3..];
                rest.find("</v>").map(|e| &rest[..e])
            }) {
                if is_shared {
                    s.parse::<usize>()
                        .ok()
                        .and_then(|idx| shared.get(idx))
                        .cloned()
                        .unwrap_or_default()
                } else {
                    unescape_xml(s)
                }
            } else if let Some(s) = cell.find("<t>").and_then(|i| {
                let rest = &cell[i + 3..];
                rest.find("</t>").map(|e| &rest[..e])
            }) {
                unescape_xml(s)
            } else {
                String::new()
            };
            cells.push(val);
        }
        if !cells.is_empty() {
            rows.push(cells);
            if rows.len() >= max_rows {
                break;
            }
        }
    }
    Ok(rows)
}

fn unescape_xml(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

pub(super) fn present_goal_plan(db_path: &Path, args: &Arguments) -> ToolResult {
    workflow_tools::get_goal(db_path, args)
}

pub(super) fn present_work_result(args: &Arguments) -> ToolResult {
    Ok(json!({
        "title": args.get("title").and_then(Value::as_str).unwrap_or("任务执行结果"),
        "summary": args.get("summary").and_then(Value::as_str).unwrap_or(""),
        "changed_files": args.get("changed_files").cloned().unwrap_or_else(|| json!([])),
        "project": args.get("project").and_then(Value::as_str),
        "presented_at": chrono::Utc::now().to_rfc3339()
    }))
}
