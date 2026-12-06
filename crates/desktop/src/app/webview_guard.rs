//! WebView 导航兜底。
//!
//! 开发期界面由 Vite 提供（`http://localhost:1420`）。当 dev server 没起来、
//! 被关闭或热更新期间断连时，WebView2 会显示自带的错误页（「无法访问此页面」
//! 之类），用户只能看到一片报错，且无法自己恢复。
//!
//! 这里在窗口创建后监听 `NavigationCompleted`：导航失败（排除用户主动取消）
//! 就 `NavigateToString` 一个本地兜底页。兜底页不依赖网络，自带重试按钮，并在
//! 目标是 http(s) 时轮询探测，服务恢复后自动跳回应用界面。

use tauri::Manager;

/// 给主窗口安装导航失败兜底；找不到窗口时只记日志。
pub fn install(app: &tauri::App) {
    let Some(window) = app.get_webview_window("main") else {
        log::warn!("main window not found; navigation fallback disabled");
        return;
    };
    let target = window.url().map(|url| url.to_string()).unwrap_or_default();
    if let Err(error) = window.with_webview(move |webview| {
        #[cfg(windows)]
        install_windows(&webview, &target);
        #[cfg(not(windows))]
        {
            let _ = (&webview, &target);
        }
    }) {
        log::warn!("install navigation fallback failed: {error}");
    }
}

/// 兜底页：深色、居中，显示目标地址与重试按钮，并自动轮询等待服务恢复。
fn fallback_page(target: &str) -> String {
    // 目标地址来自窗口 URL，可能含引号等字符；用 JSON 字面量避免脚本注入。
    let target_literal = serde_json::to_string(target).unwrap_or_else(|_| "\"\"".to_string());
    let target_text = html_escape(target);
    format!(
        r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Agent</title>
<style>
  :root {{ color-scheme: dark; }}
  html, body {{ height: 100%; margin: 0; }}
  body {{
    display: flex; align-items: center; justify-content: center;
    background: #16181d; color: #e6e8ee;
    font-family: "Segoe UI", "Microsoft YaHei", system-ui, sans-serif;
  }}
  .card {{ max-width: 560px; padding: 32px 36px; text-align: center; }}
  .badge {{
    width: 44px; height: 44px; margin: 0 auto 18px; border-radius: 12px;
    display: flex; align-items: center; justify-content: center;
    background: #2a2f3a; color: #ffb454; font-size: 22px; font-weight: 600;
  }}
  h1 {{ margin: 0 0 10px; font-size: 20px; font-weight: 600; }}
  p {{ margin: 0 0 6px; color: #9aa3b2; font-size: 14px; line-height: 1.6; }}
  code {{
    display: inline-block; max-width: 100%; margin: 10px 0 18px; padding: 6px 10px;
    border-radius: 6px; background: #20242c; color: #7fb7ff; font-size: 12px;
    overflow-wrap: anywhere;
  }}
  button {{
    padding: 9px 22px; border: 0; border-radius: 8px; cursor: pointer;
    background: #4c8dff; color: #fff; font-size: 14px;
  }}
  button:hover {{ background: #5f9bff; }}
  .hint {{ margin-top: 14px; font-size: 12px; color: #6b7382; }}
</style>
</head>
<body>
  <div class="card">
    <div class="badge">!</div>
    <h1>界面没有加载出来</h1>
    <p>应用正在自动重试，恢复后会直接回到界面。</p>
    <code>{target_text}</code>
    <div><button id="retry" type="button">立即重试</button></div>
    <div class="hint" id="hint">开发环境请确认 Vite 已在运行（cargo make tauri-dev）</div>
  </div>
<script>
  const target = {target_literal};
  const retry = () => {{
    if (target) {{
      location.replace(target);
    }} else {{
      location.reload();
    }}
  }};
  document.getElementById('retry').addEventListener('click', retry);
  if (/^https?:/i.test(target)) {{
    const timer = setInterval(async () => {{
      try {{
        await fetch(target, {{ mode: 'no-cors', cache: 'no-store' }});
        clearInterval(timer);
        location.replace(target);
      }} catch (_) {{
        // 服务还没起来，继续等。
      }}
    }}, 1500);
  }}
</script>
</body>
</html>"#
    )
}

/// 把地址转义进 HTML 文本节点。
fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Windows 实现：注册 `NavigationCompleted`，失败时切到兜底页。
#[cfg(windows)]
fn install_windows(webview: &tauri::webview::PlatformWebview, target: &str) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2NavigationCompletedEventArgs,
        COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED, COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN,
    };
    use webview2_com::NavigationCompletedEventHandler;
    use windows::core::HSTRING;

    let controller = webview.controller();
    let core: ICoreWebView2 = match unsafe { controller.CoreWebView2() } {
        Ok(core) => core,
        Err(error) => {
            log::warn!("core webview unavailable; navigation fallback disabled: {error}");
            return;
        }
    };

    let page = fallback_page(target);
    let handler = NavigationCompletedEventHandler::create(Box::new(
        move |sender: Option<ICoreWebView2>,
              args: Option<ICoreWebView2NavigationCompletedEventArgs>| {
            let (Some(sender), Some(args)) = (sender, args) else {
                return Ok(());
            };
            // 成功就什么都不做；失败里再排除「被新的导航取消」，否则热更新
            // 期间的正常取消也会误触发兜底页。
            let mut succeeded = windows::core::BOOL(0);
            let _ = unsafe { args.IsSuccess(&mut succeeded) };
            if succeeded.as_bool() {
                return Ok(());
            }
            let mut status = COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN;
            let _ = unsafe { args.WebErrorStatus(&mut status) };
            if status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                return Ok(());
            }
            log::warn!("webview navigation failed ({status:?}); showing fallback page");
            if let Err(error) = unsafe { sender.NavigateToString(&HSTRING::from(page.as_str())) } {
                log::warn!("show navigation fallback failed: {error}");
            }
            Ok(())
        },
    ));
    let mut token = 0i64;
    if let Err(error) = unsafe { core.add_NavigationCompleted(&handler, &mut token) } {
        log::warn!("register navigation fallback failed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_page_embeds_target_and_escapes_markup() {
        let page = fallback_page("http://localhost:1420/?a=1&b=<x>");
        // 脚本里的目标地址是 JSON 字面量，页面正文里的地址做过 HTML 转义。
        assert!(page.contains(r#""http://localhost:1420/?a=1&b=<x>""#));
        assert!(page.contains("http://localhost:1420/?a=1&amp;b=&lt;x&gt;"));
    }

    #[test]
    fn fallback_page_has_manual_retry_and_auto_poll() {
        let page = fallback_page("http://localhost:1420");
        assert!(page.contains("立即重试"));
        assert!(page.contains("if (/^https?:/i.test(target))"));
        assert!(page.contains("location.replace(target)"));
    }
}
