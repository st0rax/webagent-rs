//! DOM-Inspektion, Login und Live-Diagnose des Web-Backends.
//!
//! Extrahiert aus `mod.rs` am 2026-08-09 (browser-Split). Die Methoden bauen
//! auf den `operations`-Free-Fns auf. `dismiss_consent` ist `pub(crate)`
//! (vom `send`-Pfad gerufen), `account_label_js` ebenso
//! (Regressionstest in `mod.rs`).

use std::time::{Duration, Instant};

use serde_json::Value;

use webagent_core::brain::{BrainBackend, SessionState};

use super::{operations, LiveDiagnosis, WebBrainBackend};

/// Ergebnis von [`WebBrainBackend::probe_stop_by_disappearance`]:
/// `(waehrend der Generierung, danach, Stop-Kandidaten)`.
///
/// Der dritte Teil ist der eigentliche Ertrag — die Elemente, die es nur
/// während der Antwort gab oder die sich an gleicher Stelle verändert haben.
pub type StopDiff = (
    Vec<crate::brain_probe::Candidate>,
    Vec<crate::brain_probe::Candidate>,
    Vec<crate::brain_probe::Candidate>,
);

fn is_terminal_image_generation_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "limit for image generation",
        "limit for image generations",
        "image generation is not available",
        "can't create more images",
        "cannot create more images",
        "keine weiteren bilder erstellen",
        "bildgenerierung ist nicht verfuegbar",
        "upgrade your plan",
        "upgrade dein abo",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

impl WebBrainBackend {
    pub fn mark_image_generation_baseline(&self) -> Result<(), String> {
        self.eval_js(
            r#"(()=>{const key=src=>{try{const u=new URL(src,location.href);return u.searchParams.get('id')||u.pathname}catch(e){return src}};window.__webagentImageBaseline=[...document.images].map(img=>key(img.currentSrc||img.src||'')).filter(Boolean);window.__webagentCanvasBaselineCount=document.querySelectorAll('canvas').length;return window.__webagentImageBaseline.length})()"#,
        )
        .map(|_| ())
    }

    pub fn dom_report(&self) -> Result<Value, String> {
        let mut guard = self.driver.borrow_mut();
        let driver = guard
            .as_mut()
            .ok_or_else(|| "Backend nicht gestartet".to_string())?;
        operations::dom_report(driver.as_mut(), &self.selectors)
    }

    /// Diagnose-Hilfe: beliebiges JS am aktiven Target auswerten. Nur für
    /// `examples/`/Tools zur Selektor-Analyse gedacht — nicht im Agentenpfad nutzen.
    pub fn eval_js(&self, expr: &str) -> Result<Value, String> {
        self.eval(expr)
    }

    /// Holt das neueste grosse, sichtbare Bild aus einer Assistentenantwort
    /// als Base64. Der Fetch laeuft im angemeldeten Browserkontext, damit auch
    /// `blob:`-URLs und cookie-geschuetzte Provider-Ressourcen funktionieren.
    pub fn latest_generated_image(&self) -> Result<Option<(String, String)>, String> {
        let expression = r#"(async()=>{
          const visible=e=>{const r=e.getBoundingClientRect();const s=getComputedStyle(e);return r.width>0&&r.height>0&&s.display!=='none'&&s.visibility!=='hidden'};
          const imageKey=src=>{try{const u=new URL(src,location.href);return u.searchParams.get('id')||u.pathname}catch(e){return src}};
          const baseline=new Set(window.__webagentImageBaseline||[]);
          const isNewImage=img=>!baseline.has(imageKey(img.currentSrc||img.src||''));
          const images=[...document.querySelectorAll('img')].filter(img=>visible(img)&&img.naturalWidth>=256&&img.naturalHeight>=256&&isNewImage(img));
          for(let i=images.length-1;i>=0;i--){
            const img=images[i];
            if(img.closest('form,[data-attachment],[class*=avatar i]')) continue;
            const src=img.currentSrc||img.src;
            if(!src) continue;
            try{
              const response=await fetch(src,{credentials:'include'});
              if(!response.ok) continue;
              const blob=await response.blob();
              if(!blob.type.startsWith('image/')) continue;
              const data=await new Promise((resolve,reject)=>{const reader=new FileReader();reader.onload=()=>resolve(reader.result);reader.onerror=()=>reject(reader.error);reader.readAsDataURL(blob)});
              const comma=data.indexOf(',');
              return {mime_type:blob.type||'image/png',base64:data.slice(comma+1)};
            }catch(e){}
          }
          const canvases=[...document.querySelectorAll('canvas')].slice(window.__webagentCanvasBaselineCount||0).filter(c=>visible(c)&&c.width>=256&&c.height>=256);
          for(let i=canvases.length-1;i>=0;i--){
            try{const data=canvases[i].toDataURL('image/png');return {mime_type:'image/png',base64:data.slice(data.indexOf(',')+1)}}catch(e){}
          }
          const elements=[...document.querySelectorAll('main *')].filter(e=>visible(e)&&!e.dataset.webagentBaselineBackground).reverse();
          for(const element of elements){
            const match=getComputedStyle(element).backgroundImage.match(/^url\(["']?(.*?)["']?\)$/);
            if(!match) continue;
            const r=element.getBoundingClientRect();if(r.width<256||r.height<256) continue;
            try{const response=await fetch(match[1],{credentials:'include'});if(!response.ok)continue;const blob=await response.blob();if(!blob.type.startsWith('image/'))continue;const data=await new Promise((resolve,reject)=>{const reader=new FileReader();reader.onload=()=>resolve(reader.result);reader.onerror=()=>reject(reader.error);reader.readAsDataURL(blob)});return {mime_type:blob.type||'image/png',base64:data.slice(data.indexOf(',')+1)}}catch(e){}
          }
          return null;
        })()"#;
        let mut guard = self.driver.borrow_mut();
        let driver = guard
            .as_mut()
            .ok_or_else(|| "Backend nicht gestartet".to_string())?;
        let value = driver
            .evaluate_async(expression)
            .map_err(|e| e.to_string())?;
        if value.is_null() {
            let box_value = driver
                .evaluate(r#"(()=>{const visible=e=>{const r=e.getBoundingClientRect();return r.width>0&&r.height>0};const key=src=>{try{const u=new URL(src,location.href);return u.searchParams.get('id')||u.pathname}catch(e){return src}};const baseline=new Set(window.__webagentImageBaseline||[]);const images=[...document.querySelectorAll('img')].filter(i=>visible(i)&&i.naturalWidth>=256&&i.naturalHeight>=256&&!baseline.has(key(i.currentSrc||i.src||''))&&!i.closest('form,[data-attachment],[class*=avatar i]'));const image=images.at(-1);if(!image)return null;const r=image.getBoundingClientRect();return{x:r.left+scrollX,y:r.top+scrollY,width:r.width,height:r.height,scale:Math.max(1,Math.min(2,image.naturalWidth/r.width))}})()"#)
                .map_err(|e| e.to_string())?;
            if box_value.is_null() {
                return Ok(None);
            }
            let number = |name: &str| {
                box_value
                    .get(name)
                    .and_then(Value::as_f64)
                    .ok_or_else(|| format!("Bild-Ausschnitt ohne {name}"))
            };
            let base64 = driver
                .capture_png_clip_base64(
                    number("x")?,
                    number("y")?,
                    number("width")?,
                    number("height")?,
                    number("scale")?,
                )
                .map_err(|e| e.to_string())?;
            return Ok(Some(("image/png".to_string(), base64)));
        }
        let mime = value
            .get("mime_type")
            .and_then(Value::as_str)
            .ok_or_else(|| "Bildartefakt ohne MIME-Typ".to_string())?;
        let base64 = value
            .get("base64")
            .and_then(Value::as_str)
            .ok_or_else(|| "Bildartefakt ohne Base64-Daten".to_string())?;
        if base64.len() < 128 {
            return Err("Bildartefakt ist unerwartet klein".to_string());
        }
        Ok(Some((mime.to_string(), base64.to_string())))
    }

    pub fn image_generation_report(&self) -> String {
        let expression = r#"(()=>{const visible=e=>{const r=e.getBoundingClientRect();return r.width>0&&r.height>0};const imgs=[...document.images].filter(visible);const large=imgs.filter(i=>i.naturalWidth>=256&&i.naturalHeight>=256);const canvases=[...document.querySelectorAll('canvas')].filter(visible);const assistant=[...document.querySelectorAll('[data-message-author-role="assistant"],[data-testid*="assistant" i],article')].filter(visible);const composer=[...document.querySelectorAll('textarea,[contenteditable="true"],[role="textbox"]')].filter(visible).at(-1);const draft=('value' in (composer||{})?composer.value:composer?.innerText)||'';return {url:location.href,images:imgs.length,large_images:large.length,assistant_large_images:large.filter(i=>i.closest('[data-message-author-role="assistant"],[data-testid*="assistant" i],article')).length,canvases:canvases.length,large_canvases:canvases.filter(c=>c.width>=256&&c.height>=256).length,draft:draft.trim().slice(-300),last_assistant:(assistant.at(-1)?.innerText||'').trim().slice(-500),page_tail:(document.body.innerText||'').trim().slice(-800)}})()"#;
        self.eval_js(expression)
            .map(|value| value.to_string())
            .unwrap_or_else(|error| format!("Diagnose fehlgeschlagen: {error}"))
    }

    pub fn image_generation_provider_error(&self) -> Option<String> {
        let text = self
            .eval_js(
                r#"(()=>{const visible=e=>{const r=e.getBoundingClientRect();return r.width>0&&r.height>0};const nodes=[...document.querySelectorAll('[data-message-author-role="assistant"],[data-testid*="assistant" i],article')].filter(visible);return(nodes.at(-1)?.innerText||'').trim().slice(-1000)})()"#,
            )
            .ok()?
            .as_str()?
            .trim()
            .to_string();
        if text.is_empty() {
            return None;
        }
        is_terminal_image_generation_error(&text).then_some(text)
    }

    /// Nudge the WebView renderer with a tiny CDP pointer move.
    ///
    /// Needed for **onscreen and offscreen** headed/`WS_EX_NOACTIVATE` tiles —
    /// not only offscreen. Chromium can freeze painting and trusted input until
    /// it sees a real pointer movement; without this nudge the user must
    /// mouseover the window before send/click works. Call before every
    /// send/input step and periodically during long generation polls.
    pub fn wake_renderer(&self) {
        if let Some(driver) = self.driver.borrow_mut().as_mut() {
            super::stall_guard::nudge_renderer(driver.as_mut());
        }
    }

    /// D-2: Liveness-Gate vor einer harten Navigation.
    ///
    /// Entscheidung: `Ok(())` heisst „der Renderer lebt, navigiere“;
    /// `Err(..)` heisst „der Renderer haengt, **nicht** navigieren“ — die
    /// Navigation wuerde sonst das volle Navigationsbudget verbrauchen und
    /// den Turn beenden, ohne die Ursache zu nennen.
    ///
    /// Zwei Stufen: Nudge + Ping, danach zweiter Nudge + Ping. Ein eingefrorener
    /// Renderer wird manchmal erst vom zweiten Pointer-Pfad wieder wach.
    ///
    /// Danach (Fallback): Fenster onscreen holen und **eine** Stufe pruefen.
    pub(crate) fn ensure_renderer_ready_for_navigation(&self, phase: &str) -> Result<(), String> {
        let budget = webagent_core::timeouts::webview_probe_timeout();
        let first = {
            let mut guard = self.driver.borrow_mut();
            let driver = guard
                .as_mut()
                .ok_or_else(|| "Backend nicht gestartet".to_string())?;
            super::stall_guard::guard_navigation_full(driver.as_mut(), budget, phase)
        };
        if first.is_ok() {
            return Ok(());
        }
        // Stufe 2: Das Fenster onscreen holen. Ein geparktes WebView (-32000,
        // NOACTIVATE) antwortet per CDP nicht zuverlaessig — genau das ist der
        // bekannte Freeze-Fall. Der Aufrufer entscheidet danach ueber den
        // naechsten Schritt.
        let _ = self.reveal_onscreen();
        let mut guard = self.driver.borrow_mut();
        let driver = guard
            .as_mut()
            .ok_or_else(|| "Backend nicht gestartet".to_string())?;
        super::stall_guard::guard_navigation_after_wake(driver.as_mut(), budget, phase)
    }

    /// Deprecated alias for [`Self::wake_renderer`].
    ///
    /// Kept so older callers keep compiling; the name lied — onscreen headed
    /// `WS_EX_NOACTIVATE` windows need the same wake.
    #[deprecated(note = "use wake_renderer — needed for onscreen and offscreen tiles")]
    pub fn wake_offscreen_renderer(&self) {
        self.wake_renderer();
    }

    /// After a wake, cheap CDP liveness check. Fail loudly instead of spinning
    /// until a full generation timeout on a dead WebView.
    pub(crate) fn ensure_renderer_responsive(&self) -> Result<(), String> {
        self.eval("1").map(|_| ()).map_err(|_| {
            "renderer_unresponsive: WebView answered no CDP after wake — recycle tab / restart brain"
                .to_string()
        })
    }

    /// Wake then probe. Use on Result-returning input paths so a frozen
    /// renderer surfaces immediately.
    pub(crate) fn wake_renderer_or_err(&self) -> Result<(), String> {
        self.wake_renderer();
        self.ensure_renderer_responsive()
    }

    pub(crate) fn is_cloudflare_blocked(&self) -> bool {
        let mut guard = self.driver.borrow_mut();
        match guard.as_mut() {
            Some(driver) => operations::is_cloudflare_blocked(driver.as_mut()),
            None => false,
        }
    }

    pub(crate) fn dismiss_consent(&self) -> bool {
        let mut guard = self.driver.borrow_mut();
        match guard.as_mut() {
            Some(driver) => operations::dismiss_consent(driver.as_mut(), &self.selectors),
            None => false,
        }
    }

    ///
    /// Noetig, weil `interactive_login` sofort mit "schon eingeloggt" abbricht, sobald
    /// `is_logged_in()` true meldet, und das ist zu optimistisch: die Pruefung genuegt
    /// sich mit einem sichtbaren Composer, den kimi und mistral auch anonym zeigen.
    /// Der Nutzer kaeme dort nie zum Anmelden. Deckt ausserdem den Fall ab, dass gar
    /// kein Login fehlt, sondern nur ein Dialog zu bestaetigen ist (mistral-AGB).
    ///
    /// Gibt das Tool selbst nichts ein — der Nutzer handelt, wir halten nur das Fenster.
    /// Hält das Fenster offen bis Timeout oder manuelles Schließen.
    /// Rückgabe: best-effort Account-Label/E-Mail, falls im DOM sichtbar.
    pub fn hold_window_open(&mut self, timeout: Duration) -> Result<Option<String>, String> {
        // Offscreen starten, nur fuer die Nutzeraktion onscreen holen, danach parken.
        self.start(true)?;
        let _ = self.reveal_onscreen();
        let start = Instant::now();
        let mut last_label: Option<String> = None;
        // Nur Sync-DOM lesen. account_label()'s Async-Pfad klickt Profilmenüs /
        // Openers (inkl. Google-SSO) — alle ~500 ms → endlos Edge-Tabs
        // (support.google.com / OAuth), gemessen venice Login 2026-12-12.
        let accept = |raw: String| -> Option<String> {
            webagent_core::account_slots::plausible_account_email(&raw)
        };
        while start.elapsed() < timeout {
            // Verschwindet der Tab (Nutzer hat das Fenster geschlossen), schlaegt der
            // naechste Eval fehl — das ist unser Fertig-Signal.
            if self.eval("1").is_err() {
                break;
            }
            if let Some(label) = self
                .eval(&self.account_label_js())
                .ok()
                .and_then(|v| v.as_str().map(|s| s.to_string()))
                .and_then(accept)
            {
                last_label = Some(label);
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        // Kurz warten, damit die Session ins Profil geflusht wird.
        std::thread::sleep(Duration::from_secs(2));
        self.park_if_revealed();
        let _ = self.stop();
        Ok(last_label)
    }

    /// Liest den eingeloggten Account (E-Mail oder Anzeigename) aus der Seite —
    /// fuer den REPL-Startbanner (pi.dev-Stil). Bevorzugt eine E-Mail; sonst den
    /// Text/Titel eines User-/Account-/Avatar-Elements. `None`, wenn nichts Plausibles
    /// gefunden wird (z.B. nicht eingeloggt). Erst Sync-DOM (gemini-tauglich), dann
    /// Async: Storage/API/`/me` + kurzes Account-Menü (chatgpt/claude/…).
    pub fn account_label(&self) -> Option<String> {
        // Nur plausible Nutzer-Mails (kein support@…, kein „Kontomenü öffnen“).
        let accept = |raw: String| -> Option<String> {
            webagent_core::account_slots::plausible_account_email(&raw)
        };

        if let Some(raw) = self
            .eval(&self.account_label_js())
            .ok()
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .and_then(accept)
        {
            return Some(raw);
        }

        // Viele Anbieter zeigen die Mail erst im Profilmenü oder nur in /me.
        let mut guard = self.driver.borrow_mut();
        let driver = guard.as_mut()?;
        let value = driver.evaluate_async(&self.account_label_async_js()).ok()?;
        value.as_str().map(|s| s.to_string()).and_then(accept)
    }

    /// Kurze Liste der sichtbaren Bedienelemente — als Beweismittel, wenn kein
    /// Stop-Button erkannt wurde.
    ///
    /// Erfasst bewusst auch Knoepfe ohne Text: der Stop-Knopf ist in diesen
    /// Oberflaechen meist ein reiner Icon-Button. Sein Name steckt dann im
    /// `<title>`/`<desc>` des SVG, in `id`, `data-testid` oder `aria-label` —
    /// deshalb werden genau diese Merkmale ausgegeben und nicht der Text.
    pub(crate) fn visible_button_inventory(&self) -> String {
        // Reihenfolge ist hier alles.
        //
        // Erster Versuch nahm die ersten 14 Knoepfe in DOM-Reihenfolge — und die
        // Seitenleiste steht im DOM vorn. Ergebnis waren fuenf Listen voller
        // "Suchen", "Seitenleiste schliessen" und "Weitere Optionen fuer
        // <Chattitel>", bei kimi elfmal "Mehr". Kein einziges Element aus dem
        // Eingabebereich, wo der Stop-Knopf sitzt: die Messung war wertlos.
        //
        // Der Stop-Knopf sitzt in allen diesen Oberflaechen unten am Composer.
        // Deshalb von unten nach oben, und Navigations-/Seitenleisten-Container
        // fliegen raus. Das ist generisch statt pro Anbieter geraten.
        let js = r#"(function(){
var cand=[],seen=[];
function imSeitenband(el){
  for(var p=el;p;p=p.parentElement){
    var tag=(p.tagName||'').toLowerCase();
    if(tag==='nav'||tag==='aside')return true;
    var c=((p.className||'')+'').toLowerCase();
    if(c.indexOf('sidebar')>=0||c.indexOf('side-bar')>=0||c.indexOf('history')>=0)return true;
    if((p.getAttribute&&(p.getAttribute('id')||'').toLowerCase().indexOf('sidebar')>=0))return true;
  }
  return false;
}

['button','[role=button]'].forEach(function(s){try{
document.querySelectorAll(s).forEach(function(b){
  if(seen.indexOf(b)>=0)return;seen.push(b);
  var r=b.getBoundingClientRect();if(r.width<=0||r.height<=0)return;
  if(imSeitenband(b))return;
  var svgt='';try{var st=b.querySelector('svg title,svg desc');if(st)svgt=(st.textContent||'').trim();}catch(e){}
  var id=b.getAttribute('id')||'',al=b.getAttribute('aria-label')||'',
      dt=b.getAttribute('data-testid')||'',
      cls=(b.className||'').toString().slice(0,160),
      t=((b.innerText||b.textContent||'')+'').replace(/\s+/g,' ').trim().slice(0,24);
  var parts=[];
  if(al)parts.push('aria='+al);
  if(dt)parts.push('testid='+dt);
  if(id)parts.push('id='+id);
  if(svgt)parts.push('svg='+svgt);
  if(t)parts.push('txt='+t);
  if(cls)parts.push('cls='+cls);
  if(parts.length)cand.push({y:r.top,s:'{'+parts.join(' ')+'}'});
});}catch(e){}});
// Unterste zuerst: der Composer und sein Stop-Knopf sitzen am Fuss der Seite.
cand.sort(function(a,b){return b.y-a.y;});
return cand.slice(0,12).map(function(c){return c.s;}).join(' ');})()"#;
        self.eval_str(js)
    }

    /// DOM-Signatur der sichtbaren Bedienelemente — als Diagnose fuer die
    /// Fertig-Erkennung.
    ///
    /// Die [`Self::visible_button_inventory`] filtert Sidebar und
    /// Navigation heraus; fuer die Frage "welches Element zeigt an, dass der
    /// Provider noch arbeitet?" brauchen wir aber *alles* Sichtbare:
    /// `data-testid`, `aria-label`, `title` und kurzer Text. Der Befund fuer
    /// ChatGPT war: die Inventur war leer, obwohl die Oberflaeche waehrend der
    /// Generierung einen Stop-Knopf zeigt — ohne diese Signatur bleibt die
    /// Ursache unsichtbar.
    pub(crate) fn generation_dom_signature(&self) -> String {
        let js = r#"(function(){
var out=[];
function push(el,kind){
  try{
    var r=el.getBoundingClientRect();if(r.width<=0||r.height<=0)return;
    var parts=[kind];
    var dt=el.getAttribute('data-testid');if(dt)parts.push('testid='+dt);
    var al=el.getAttribute('aria-label');if(al)parts.push('aria='+al);
    var ti=el.getAttribute('title');if(ti)parts.push('title='+ti);
    var sv='';try{var st=el.querySelector('svg title,svg desc');if(st)sv=(st.textContent||'').trim();}catch(e){}
    if(sv)parts.push('svg='+sv);
    var tx=((el.innerText||el.textContent||'')+'').replace(/\s+/g,' ').trim().slice(0,40);
    if(tx)parts.push('txt='+tx);
    var cls=((el.className||'')+'').toString().slice(0,60);
    if(cls)parts.push('cls='+cls);
    out.push(parts.join(' '));
  }catch(e){}
}
// (1) Der Composer zuerst: dort sitzt der Stop-Knopf. Die Seitenleiste hat
// Dutzende Knoepfe und wuerde die Liste sonstFuell der Sichtbarkeit zuschieben.
var form=document.querySelector('form');
if(form){
  var fl=[];
  form.querySelectorAll('button,[role=button]').forEach(function(e){
    try{
      var r=e.getBoundingClientRect();if(r.width<=0||r.height<=0)return;
      var parts=['composer-btn'];
      ['data-testid','aria-label','title','data-state','data-tooltip-content','id'].forEach(function(a){
        var v=e.getAttribute(a);if(v)parts.push(a+'='+v);
      });
      var sv='';try{var st=e.querySelector('svg title,svg desc');if(st)sv=(st.textContent||'').trim();}catch(x){}
      if(sv)parts.push('svg='+sv);
      var cls=((e.className||'')+'').toString().slice(0,50);
      if(cls)parts.push('cls='+cls);
      fl.push(parts.join(' '));
    }catch(e){}
  });
  if(fl.length)out.push('COMPOSER['+fl.join(' | ')+']');
}
// (2) Alle sichtbaren data-testid-Elemente (ChatGPT markiert damit die
// relevanten Knoepfe) — ohne die Seitenleiste.
var dts=[];
document.querySelectorAll('[data-testid]').forEach(function(e){
  try{
    var r=e.getBoundingClientRect();if(r.width<=0||r.height<=0)return;
    var p=(e.tagName||'')+' testid='+e.getAttribute('data-testid');
    var al=e.getAttribute('aria-label');if(al)p+=' aria='+al;
    dts.push(p);
  }catch(e){}
});
if(dts.length)out.push('TESTIDS['+dts.slice(0,40).join(' | ')+']');
return out.join(' || ');})()"#;
        self.eval_str(js)
    }

    /// Baut das JS für [`Self::account_label`] — getrennt, damit prüfbar ist,
    /// dass es das Prelude mitbringt.
    ///
    /// Hohe Praezision statt Vollstaendigkeit: lieber `None` als ein
    /// Avatar-Alt-Text. (1) konfigurierter per-Brain-`account`-Selektor, (2) eine
    /// E-Mail irgendwo im DOM/Attributen/data-*, (3) „angemeldet als X".
    pub(crate) fn account_label_js(&self) -> String {
        let account_sels = self.sel_js("account", &[]);
        format!(
            r#"(function(){{{prelude}
function clean(t){{return (t||'').replace(/\s+/g,' ').trim();}}
var EMAIL=/[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{{2,}}/gi;
function isJunk(email){{
  var e=(email||'').toLowerCase();
  var at=e.indexOf('@');if(at<1)return true;
  var local=(e.slice(0,at).split('+')[0]),domain=e.slice(at+1);
  if(/^(noreply|no-reply|mailer-daemon|user|test|example|demo)$/.test(local))return true;
  if(/^(example\.(com|org|net)|test\.com|localhost|email\.com)$/.test(domain))return true;
  var provider=/^(anthropic\.com|openai\.com|chatgpt\.com|google\.com|microsoft\.com|mistral\.ai|deepseek\.com|moonshot\.cn|qwen\.ai|z\.ai|venice\.ai|perplexity\.ai)$/.test(domain);
  if(provider&&/^(support|help|privacy|legal|abuse|security|postmaster|info|contact|admin)$/.test(local))return true;
  return false;
}}
function fromText(t){{
  var s=clean(t);if(!s)return null;
  EMAIL.lastIndex=0;
  var m;
  while((m=EMAIL.exec(s))){{if(!isJunk(m[0]))return m[0];}}
  return null;
}}
function scanAttrs(root){{
  var els=(root||document).querySelectorAll('[aria-label],[title],[alt],[data-email],[data-user-email]');
  for(var i=0;i<els.length;i++){{
    var el=els[i];
    var parts=[el.getAttribute('data-email'),el.getAttribute('data-user-email'),
      el.getAttribute('aria-label'),el.getAttribute('title'),el.getAttribute('alt')];
    for(var j=0;j<parts.length;j++){{var m=fromText(parts[j]||'');if(m)return m;}}
  }}
  return null;
}}
var cfg={account_sels};
for(var i=0;i<cfg.length;i++){{try{{var el=Q(cfg[i]);if(el){{var t=clean(el.getAttribute('title')||el.getAttribute('aria-label')||el.innerText||el.textContent);var em=fromText(t);if(em)return em;}}}}catch(e){{}}}}
var attrHit=scanAttrs(document);if(attrHit)return attrHit;
var body=clean(document.body?document.body.innerText:'');
var m=fromText(body);if(m)return m;
return null;}})()"#,
            prelude = Self::JS_SEL_PRELUDE,
            account_sels = account_sels
        )
    }

    /// Async-Fallback: Storage + same-origin `/me`-APIs + kurzes Profilmenü.
    /// Gemini braucht das selten; chatgpt/claude/mistral oft schon.
    pub(crate) fn account_label_async_js(&self) -> String {
        let account_sels = self.sel_js("account", &[]);
        format!(
            r#"(async function(){{{prelude}
function clean(t){{return (t||'').replace(/\s+/g,' ').trim();}}
var EMAIL=/[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{{2,}}/gi;
function isJunk(email){{
  var e=(email||'').toLowerCase();
  var at=e.indexOf('@');if(at<1)return true;
  var local=(e.slice(0,at).split('+')[0]),domain=e.slice(at+1);
  if(/^(noreply|no-reply|mailer-daemon|user|test|example|demo)$/.test(local))return true;
  if(/^(example\.(com|org|net)|test\.com|localhost|email\.com)$/.test(domain))return true;
  var provider=/^(anthropic\.com|openai\.com|chatgpt\.com|google\.com|microsoft\.com|mistral\.ai|deepseek\.com|moonshot\.cn|qwen\.ai|z\.ai|venice\.ai|perplexity\.ai)$/.test(domain);
  if(provider&&/^(support|help|privacy|legal|abuse|security|postmaster|info|contact|admin)$/.test(local))return true;
  return false;
}}
function fromText(t){{
  var s=clean(t);if(!s)return null;
  EMAIL.lastIndex=0;
  var m;
  while((m=EMAIL.exec(s))){{if(!isJunk(m[0]))return m[0];}}
  return null;
}}
function walk(obj, depth){{
  if(depth>8||obj==null)return null;
  if(typeof obj==='string')return fromText(obj);
  if(typeof obj!=='object')return null;
  if(typeof obj.email==='string'){{var e=fromText(obj.email);if(e)return e;}}
  if(typeof obj.user_email==='string'){{var e2=fromText(obj.user_email);if(e2)return e2;}}
  if(typeof obj.emailAddress==='string'){{var e3=fromText(obj.emailAddress);if(e3)return e3;}}
  if(Array.isArray(obj.emailAddresses)){{
    for(var ei=0;ei<obj.emailAddresses.length;ei++){{
      var ea=obj.emailAddresses[ei];
      if(!ea)continue;
      if(typeof ea==='string'){{var es=fromText(ea);if(es)return es;}}
      if(typeof ea.emailAddress==='string'){{var e4=fromText(ea.emailAddress);if(e4)return e4;}}
    }}
  }}
  if(obj.user&&typeof obj.user==='object'){{var u=walk(obj.user, depth+1);if(u)return u;}}
  if(obj.account&&typeof obj.account==='object'){{var ac=walk(obj.account, depth+1);if(ac)return ac;}}
  if(obj.profile&&typeof obj.profile==='object'){{var pr=walk(obj.profile, depth+1);if(pr)return pr;}}
  if(Array.isArray(obj)){{for(var i=0;i<obj.length&&i<40;i++){{var a=walk(obj[i], depth+1);if(a)return a;}}}}
  else {{var keys=Object.keys(obj);for(var k=0;k<keys.length&&k<80;k++){{
    var key=keys[k];
    // Auth-Objekte durchsuchen (Clerk/Session), nur echte Secrets überspringen.
    if(/^(password|passwd|refresh_token|access_token|id_token|client_secret)$/i.test(key))continue;
    if(/token|secret|cookie/i.test(key)&&!/email|user|account|profile/i.test(key))continue;
    var v=walk(obj[key], depth+1);if(v)return v;
  }}}}
  return null;
}}
function scanDom(){{
  var cfg={account_sels};
  for(var i=0;i<cfg.length;i++){{try{{var el=Q(cfg[i]);if(el){{var t=clean(el.getAttribute('title')||el.getAttribute('aria-label')||el.innerText||el.textContent);var em=fromText(t);if(em)return em;}}}}catch(e){{}}}}
  var focused=document.querySelectorAll('[aria-label],[title],[data-email],[data-user-email],[data-user]');
  for(var f=0;f<focused.length;f++){{
    var el=focused[f];
    var hit=fromText([el.getAttribute('data-email'),el.getAttribute('data-user-email'),
      el.getAttribute('data-user'),el.getAttribute('aria-label'),el.getAttribute('title')].filter(Boolean).join(' '));
    if(hit)return hit;
  }}
  var body=clean(document.body?document.body.innerText:'');
  return fromText(body);
}}
function scanStorage(store){{
  try{{
    for(var i=0;i<store.length;i++){{
      var key=store.key(i)||'';
      if(/^(password|passwd|refresh_token|access_token|id_token)$/i.test(key))continue;
      var val=store.getItem(key)||'';
      var hit=fromText(val);if(hit)return hit;
      if(val.length>8&&(val.charAt(0)==='{{'||val.charAt(0)==='[')){{
        try{{var j=JSON.parse(val);var w=walk(j,0);if(w)return w;}}catch(e){{}}
      }}
    }}
  }}catch(e){{}}
  return null;
}}
var early=scanDom();if(early)return early;
var ls=scanStorage(localStorage);if(ls)return ls;
var ss=scanStorage(sessionStorage);if(ss)return ss;
try{{
  var scripts=document.querySelectorAll('script[type="application/json"],script#__NEXT_DATA__');
  for(var s=0;s<scripts.length&&s<40;s++){{
    var txt=scripts[s].textContent||'';
    if(txt.indexOf('@')<0)continue;
    try{{var parsed=JSON.parse(txt);var pw=walk(parsed,0);if(pw)return pw;}}catch(e){{}}
    var hm=fromText(txt);if(hm)return hm;
  }}
}}catch(e){{}}
var endpoints=[
  '/backend-api/me','/api/auth/session','/api/auth/session/','/api/user','/api/users/me',
  '/api/v1/me','/api/me','/api/account','/api/accounts/me','/backend-api/accounts/check/v4-2023-04-27',
  '/api/organizations','/settings/user','/v1/users/me','/api/auth/user',
  '/api/user/info','/api/v1/user','/api/v1/user/info','/user/info','/api/passport/account',
  '/api/settings/user','/chat/api/user','/api/session','/v1/api/user/info'
];
for(var e=0;e<endpoints.length;e++){{
  try{{
    var resp=await fetch(endpoints[e],{{credentials:'include',headers:{{'accept':'application/json'}}}});
    if(!resp.ok)continue;
    var text=await resp.text();
    try{{var json=JSON.parse(text);var wj=walk(json,0);if(wj)return wj;}}catch(err){{}}
    var fe=fromText(text);if(fe)return fe;
  }}catch(err){{}}
}}
// Profilmenü kurz öffnen — nur E-Mail aus dem Menü zählen, nie den Opener-Text.
var openers=[
  '[data-testid="accounts-profile-button"]',
  'button[data-testid*="profile" i]','button[data-testid*="account" i]',
  'button[aria-label*="Account" i]','button[aria-label*="Profil" i]',
  'button[aria-label*="Profile" i]','button[aria-label*="Konto" i]',
  'button[aria-label*="Kontomenü" i]',
  '[aria-label*="Google-Konto" i]','[aria-label*="Google Account" i]',
  'button[id*="profile" i]','button[id*="account" i]',
  'button.user-area__main','button[class*="avatar" i]','button[class*="user-menu" i]',
  '[class*="user-avatar" i]','[class*="account-menu" i]','img[class*="avatar" i]',
  'button[class*="user" i]','div[role="button"][class*="avatar" i]'
];
var opened=null;
for(var o=0;o<openers.length;o++){{
  try{{
    var btn=document.querySelector(openers[o]);
    if(!btn)continue;
    var r=btn.getBoundingClientRect();
    if(r.width<=0||r.height<=0)continue;
    btn.click();
    opened=btn;
    break;
  }}catch(err){{}}
}}
if(opened){{
  await new Promise(function(res){{setTimeout(res,800);}});
  try{{
    var menus=document.querySelectorAll('[role="menu"],[role="dialog"],[data-radix-menu-content],[data-state="open"],[class*="dropdown" i],[class*="popover" i]');
    for(var mi=0;mi<menus.length;mi++){{
      var mt=fromText(menus[mi].innerText||menus[mi].textContent||'');
      if(mt){{try{{opened.click();}}catch(err){{}}return mt;}}
    }}
  }}catch(err){{}}
  var after=scanDom();
  try{{opened.click();}}catch(err){{}}
  if(after)return after;
}}
return null;}})()"#,
            prelude = Self::JS_SEL_PRELUDE,
            account_sels = account_sels
        )
    }

    /// Schliesst den Browser und laesst ihn die Sitzung fertig schreiben.
    ///
    /// WebView2 schreibt Cookies, Local Storage und IndexedDB NICHT waehrend
    /// des Betriebs, sondern asynchron BEIM Schliessen — derselbe Grund, aus
    /// dem `teardown_runtime` nach dem Drop wartet, bevor es zurueckschreibt.
    /// Vorher zu warten hilft deshalb nichts: Zum Zeitpunkt des Wartens hat
    /// der Browser noch gar nichts zu schreiben begonnen.
    ///
    /// Gemessen 2026-08-22 an kimi: Nach jeder Anmeldung blieb im Profil nur
    /// ein `anonymous_refresh_token` zurueck — die Sitzung starb mit dem
    /// Fenster, und der naechste Lauf verlangte erneut eine Anmeldung.
    fn stop_and_flush(&mut self) {
        let _ = self.stop();
        std::thread::sleep(Duration::from_secs(5));
    }

    pub fn interactive_login(&mut self, timeout: Duration) -> Result<bool, String> {
        // Default offscreen; Reveal nur wenn der Nutzer wirklich handeln muss.
        self.start(true)?;
        let start = Instant::now();
        // Frueher: ein einzelner positiver is_logged_in-Poll parkte/schloss das
        // Fenster sofort. Bei OAuth/2FA oder Selektor-Drift (kurz sichtbarer
        // Indikator, Anmelden-Knopf noch da) verschwand das Fenster mitten in
        // der Anmeldung. Deshalb: Anmeldeknopf darf nicht sichtbar sein, und
        // der Login-Indikator muss mehrmals hintereinander halten.
        const STABLE_POLLS: u32 = 3;
        let already = self.is_logged_in() && !self.any_visible("login_button");
        if already {
            let mut stable = 1u32;
            while stable < STABLE_POLLS && start.elapsed() < timeout {
                std::thread::sleep(Duration::from_secs(2));
                if self.is_logged_in() && !self.any_visible("login_button") {
                    stable += 1;
                } else {
                    break;
                }
            }
            if stable >= STABLE_POLLS {
                let _ = self.stop();
                return Ok(true);
            }
        }
        let _ = self.reveal_onscreen();
        webagent_core::bench_events::eprint_line(&format!(
            "[login] Browser geöffnet — bitte im Fenster bei '{}' anmelden. Warte auf Login…",
            self.brain_id
        ));
        let mut stable = 0u32;
        loop {
            self.dismiss_consent();
            let looks_in = self.is_logged_in() && !self.any_visible("login_button");
            if looks_in {
                stable += 1;
                if stable == 1 {
                    webagent_core::bench_events::eprint_line(
                        "[login] Login-Indikator gesehen — warte auf stabile Session (Fenster bleibt offen)…",
                    );
                }
                if stable >= STABLE_POLLS {
                    self.park_if_revealed();
                    self.stop_and_flush();
                    return Ok(true);
                }
            } else {
                stable = 0;
            }
            if start.elapsed() >= timeout {
                // Auch eine NICHT erkannte Anmeldung hat Sitzungsdaten erzeugt:
                // Chromium haelt sie noch im Speicher und schreibt sie erst beim
                // geordneten Schliessen. Hart zu schliessen wirft genau die
                // Anmeldung weg, auf die hier gerade Minuten gewartet wurde.
                //
                // Bei einem Brain, dessen Indikator nach einem Website-Umbau
                // nicht mehr trifft, passiert das JEDES Mal: anmelden, Timeout,
                // Sitzung verworfen, beim naechsten Lauf wieder "Login noetig"
                // (gemessen 2026-08-22 an kimi). Dieselbe Gnadenfrist wie im
                // Erfolgsfall — danach ein letzter Blick, denn wer sich kurz vor
                // Schluss angemeldet hat, wird so noch als Erfolg erkannt.
                let logged_in_late =
                    self.is_logged_in() && !self.any_visible("login_button") && stable >= 1;
                self.park_if_revealed();
                self.stop_and_flush();
                return Ok(logged_in_late);
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    /// Skriptbasiertes Login: klickt die Login-Kette selbst durch statt auf
    /// manuelle Eingabe zu warten.
    ///
    /// Die Kette ist bewusst kurz und am Selektorbestand entlanggebaut:
    /// `login_button` (Anmelden) → ggf. `google_sso_button` (SSO-Klick) → warten
    /// bis `is_logged_in`. Mehr tut sie nicht — Passwort, 2FA und unerwartete
    /// Zwischenseiten überlässt sie dem Menschen, das Fenster bleibt dabei
    /// offen. Wer schon eingeloggt ist, bekommt sofort `true`.
    pub fn try_auto_login(&mut self, timeout: Duration) -> Result<bool, String> {
        self.start(true)?; // offscreen; Reveal sobald Nutzer nachhelfen muss
        let deadline = Instant::now() + timeout;
        if self.is_logged_in() {
            let _ = self.stop();
            return Ok(true);
        }
        let _ = self.reveal_onscreen();
        // Klick 1: "Anmelden"/"Sign in". Echte Maus-Klicks, denn Geminis SSO-
        // Buttons ignorieren synthetische `el.click()`.
        self.dismiss_consent();
        webagent_core::bench_events::eprint_line("[auto-login] klicke 'Anmelden'…");
        let first = self.click_visible_real("login_button");
        if !first {
            self.dismiss_consent();
            if !self.click_visible_real("login_button") {
                self.park_if_revealed();
                let _ = self.stop();
                return Err("Anmelden-Button nicht gefunden".into());
            }
        }
        std::thread::sleep(Duration::from_secs(2));
        // Klick 2: falls eine Google-SSO-Oberfläche erscheint, deren Button
        // mitnehmen. Nur wenn sichtbar — manche Brains loggen ohne SSO ein.
        if self.any_visible("google_sso_button") {
            webagent_core::bench_events::eprint_line("[auto-login] klicke Google-SSO…");
            self.click_visible_real("google_sso_button");
            std::thread::sleep(Duration::from_secs(3));
        }
        // Klick 3+: falls ein Kontowähler die letzte Sitzung anbietet, wird er
        // typischerweise mit EINEM weiteren Klick übernommen. Das Fenster bleibt
        // offen; der Mensch kann eingreifen, und wir pollen bis zum Timeout.
        let mut stable = 0u32;
        while Instant::now() < deadline {
            self.dismiss_consent();
            if self.is_logged_in() && !self.any_visible("login_button") {
                stable += 1;
                if stable >= 3 {
                    std::thread::sleep(Duration::from_secs(2)); // Session ins Profil flushen
                    self.park_if_revealed();
                    let _ = self.stop();
                    return Ok(true);
                }
            } else {
                stable = 0;
            }
            // Beim Google-Kontowähler sitzt die "Weiter"-Logik oft in einem
            // nicht selektorisierten Element — dafür gibt es keinen Selektorschlüssel.
            // Statt zu raten: warten, damit die Oberfläche sich stabilisiert.
            std::thread::sleep(Duration::from_secs(2));
        }
        self.park_if_revealed();
        let _ = self.stop();
        Ok(false)
    }

    /// Öffnet die Oberfläche und nimmt sie als PNG auf.
    ///
    /// Der Gegenentwurf zur DOM-Vermessung: was keinen Namen im DOM hat, hat
    /// trotzdem ein Bild. Gedacht als Vorlage für ein sehendes Brain — damit
    /// der Schwarm Oberflächen selbst vermisst, statt dass jemand die Optionen
    /// von Hand einträgt.
    pub fn live_screenshot(&mut self, headless: bool) -> Result<Vec<u8>, String> {
        self.live_screenshot_with(headless, None)
    }

    /// Wie `live_screenshot`, oeffnet vorher optional ein Menue.
    ///
    /// Ein geschlossenes Menue hat keine Eintraege im DOM — und auf einem
    /// Screenshot des Startbildschirms sieht man sie ebenso wenig. Wer wissen
    /// will, was hinter `model_menu` steckt, muss es aufklappen und DANN
    /// aufnehmen, statt Rollen-Selektoren zu raten.
    pub fn live_screenshot_with(
        &mut self,
        headless: bool,
        open_key: Option<&str>,
    ) -> Result<Vec<u8>, String> {
        self.start(headless)?;
        self.dismiss_consent();
        let _ = self.ensure_ready(webagent_core::timeouts::preflight_timeout_secs());
        let shot = {
            let mut guard = self.driver.borrow_mut();
            let driver = guard
                .as_mut()
                .ok_or_else(|| "Backend nicht gestartet".to_string())?;
            operations::live_screenshot_with(driver.as_mut(), &self.selectors, open_key)
        };
        let _ = self.stop();
        shot
    }

    /// Wartet, bis die Oberflaeche beschriftete Bedienelemente zeigt.
    /// Ein Lade-Skelett bringt sofort Dutzende leerer Platzhalter mit; ein Scan
    /// darauf sah real 107 Elemente ohne einen einzigen Namen.
    pub(crate) fn wait_for_labeled_controls(&self) {
        let mut guard = self.driver.borrow_mut();
        if let Some(driver) = guard.as_mut() {
            operations::wait_for_labeled_controls(driver.as_mut());
        }
    }

    pub fn live_survey(&mut self, headless: bool) -> Result<Value, String> {
        self.live_survey_with(headless, None)
    }

    /// Wie `live_survey`, oeffnet vorher optional ein Menue — sonst fehlen
    /// dessen Eintraege im DOM und man raet ihre Selektoren.
    pub fn live_survey_with(
        &mut self,
        headless: bool,
        open_key: Option<&str>,
    ) -> Result<Value, String> {
        self.start(headless)?;
        self.dismiss_consent();
        let _ = self.ensure_ready(webagent_core::timeouts::preflight_timeout_secs());
        let report = {
            let mut guard = self.driver.borrow_mut();
            let driver = guard
                .as_mut()
                .ok_or_else(|| "Backend nicht gestartet".to_string())?;
            operations::live_survey_with(driver.as_mut(), &self.selectors, open_key)
        };
        let _ = self.stop();
        report
    }

    /// Oberflaechen-Analyse wie die Link-Analyse in JDownloader: die offene
    /// Seite nach Bedienelementen scannen und sie per [`crate::brain_probe`]
    /// deutet. Der Aufrufer entscheidet, ob die Funde als Selektoren
    /// uebernommen werden.
    pub fn probe_surface(
        &mut self,
        headless: bool,
    ) -> Result<Vec<crate::brain_probe::Proposal>, String> {
        let (_, proposals) = self.probe_surface_with_raw(headless, None)?;
        Ok(proposals)
    }

    /// Wie ``probe_surface``, gibt aber auch die rohen DOM-Kandidaten mit
    /// zurueck — fuer die Analyse von Fehlfunden (Warum wurde der Absende-
    /// Knopf nicht erkannt?).
    pub fn probe_surface_with_raw(
        &mut self,
        headless: bool,
        open_key: Option<&str>,
    ) -> Result<
        (
            Vec<crate::brain_probe::Candidate>,
            Vec<crate::brain_probe::Proposal>,
        ),
        String,
    > {
        self.start(headless)?;
        self.dismiss_consent();
        let _ = self.ensure_ready(webagent_core::timeouts::preflight_timeout_secs());
        let result = {
            let mut guard = self.driver.borrow_mut();
            let driver = guard
                .as_mut()
                .ok_or_else(|| "Backend nicht gestartet".to_string())?;
            operations::probe_surface_with_raw(driver.as_mut(), &self.selectors, open_key)
        };
        let _ = self.stop();
        result
    }

    /// Faehrt einen Vorschlag aus ``probe_surface`` live an der offenen Seite:
    /// klicken, messbarer Zustandswechsel als Beleg, Rueckweg wiederherstellen.
    /// Passt zu `probe_surface`, weil dort derselbe (eigene) Browser laeuft.
    pub fn verify_surface(
        &mut self,
        headless: bool,
        proposal: &crate::brain_probe::Proposal,
    ) -> Result<crate::brain_probe::Verdict, String> {
        self.start(headless)?;
        self.dismiss_consent();
        let _ = self.ensure_ready(webagent_core::timeouts::preflight_timeout_secs());
        let verdict = {
            let mut guard = self.driver.borrow_mut();
            let driver = guard
                .as_mut()
                .ok_or_else(|| "Backend nicht gestartet".to_string())?;
            operations::verify_surface(driver.as_mut(), proposal)
        };
        let _ = self.stop();
        verdict
    }

    /// Oberflaechen-Analyse wie ``probe_surface``, aber mit einer zweiten Runde:
    /// wird ein Composer gefunden, aber kein Absende-Knopf, fuellt ein
    /// Testwort den Editor und scannt erneut. Viele SPAs (z.B. Perplexity)
    /// rendern den Send-Button erst, wenn Text drinsteht.
    ///
    /// `open_key`: nach dem ersten Scan diesen Vorschlag anklicken und einen
    /// weiteren Scan ausloesen — Menue-Eintraege (`model_option` etc.) sind
    /// erst sichtbar, wenn das Menue offen ist.
    pub fn probe_surface_with_fill(
        &mut self,
        headless: bool,
        open_key: Option<&str>,
    ) -> Result<
        (
            Vec<crate::brain_probe::Candidate>,
            Vec<crate::brain_probe::Proposal>,
        ),
        String,
    > {
        self.start(headless)?;
        self.dismiss_consent();
        let _ = self.ensure_ready(webagent_core::timeouts::preflight_timeout_secs());
        let result = {
            let mut guard = self.driver.borrow_mut();
            let driver = guard
                .as_mut()
                .ok_or_else(|| "Backend nicht gestartet".to_string())?;
            operations::probe_surface_with_fill(driver.as_mut(), &self.selectors, open_key)
        };
        let _ = self.stop();
        result
    }
    /// Oberflächen-Analyse **während einer laufenden Generierung**.
    ///
    /// Der Stop-Knopf existiert im Ruhezustand nicht. Ein normaler
    /// [`probe_surface`](Self::probe_surface)-Scan sieht ihn deshalb nie — und
    /// genau daran sind am 2026-08-10 die Selektor-Reparaturen für deepseek und
    /// kimi gescheitert: raten statt messen. Diese Methode sendet eine Probe,
    /// wartet, bis die Antwort nachweislich läuft, und scannt **dann**.
    ///
    /// Sie schreibt eine echte Nachricht in einen echten Chat — wie die
    /// Generation-Sequenz von `verify` und aus demselben Grund: eine Fähigkeit,
    /// die nur während einer Generierung existiert, ist ohne Generierung nicht
    /// messbar.
    ///
    /// Bricht mit Fehler ab, wenn kein Antwortsignal kommt: ein Scan im
    /// Ruhezustand wäre wertlos und würde als „Stop-Knopf nicht gefunden"
    /// missverstanden.
    pub fn probe_surface_generating(
        &mut self,
        headless: bool,
        probe: &str,
    ) -> Result<
        (
            Vec<crate::brain_probe::Candidate>,
            Vec<crate::brain_probe::Proposal>,
        ),
        String,
    > {
        use std::time::{Duration, Instant};

        self.start(headless)?;
        self.dismiss_consent();
        let _ = self.ensure_ready(webagent_core::timeouts::preflight_timeout_secs());

        let baseline = match self.send(probe) {
            Ok(b) => b,
            Err(e) => {
                let _ = self.stop();
                return Err(format!("Probe nicht absendbar: {e}"));
            }
        };

        // Warten, bis die Generierung nachweislich läuft — dieselben Signale
        // wie im Beleg-Poll (`browser/verify.rs`), nur ohne Stop-Zweig: der
        // Knopf, den wir suchen, darf hier nicht Voraussetzung sein.
        let assistant_js = self.sel_js("assistant_message", &["div.prose"]);
        let baseline_text = self.baseline_text.borrow().clone();
        let deadline = Instant::now() + webagent_core::timeouts::surface_startup_deadline();
        let mut running = false;
        while Instant::now() < deadline {
            let (count, text, _) = self.probe_generation(&assistant_js, "[]", -1);
            if count > baseline || (!text.trim().is_empty() && text != baseline_text) {
                running = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        if !running {
            let _ = self.stop();
            return Err("kein Antwort-Signal — Scan waere im Ruhezustand und damit wertlos".into());
        }

        // Kurz laufen lassen: manche Oberflächen rendern den Stop-Knopf erst
        // mit dem ersten Textchunk, nicht schon beim Absenden.
        std::thread::sleep(Duration::from_millis(1200));

        let result = {
            let mut guard = self.driver.borrow_mut();
            let driver = guard
                .as_mut()
                .ok_or_else(|| "Backend nicht gestartet".to_string())?;
            operations::scan_once(driver.as_mut())
        };
        let _ = self.stop();
        result
    }

    /// Wie [`Self::probe_surface_generating`], liefert aber TEXTCONTAINER
    /// statt Bedienelemente — die Kandidaten für `assistant_message`.
    ///
    /// Der reguläre Scan sieht nur Interaktives, ein Antwortbereich ist nichts
    /// davon. Deshalb war der Container für jedes Brain unsichtbar, und ein
    /// fehlender `assistant_message`-Selektor ließ sich nicht vermessen,
    /// sondern nur raten.
    pub fn probe_text_generating(
        &mut self,
        headless: bool,
        probe: &str,
    ) -> Result<Vec<crate::brain_probe::TextCandidate>, String> {
        use std::time::Duration;

        self.start(headless)?;
        self.dismiss_consent();
        let _ = self.ensure_ready(webagent_core::timeouts::preflight_timeout_secs());

        let baseline_text = self.baseline_text.borrow().clone();
        if let Err(e) = self.send(probe) {
            let _ = self.stop();
            return Err(format!("Probe nicht absendbar: {e}"));
        }

        // Auf Text warten, NICHT auf `assistant_message`: Wer den Selektor
        // sucht, kann ihn nicht zur Voraussetzung machen. Der Vergleich gegen
        // den Seitentext vor dem Senden kommt ohne ihn aus.
        // Feste Wartezeit statt Wachstumserkennung. Ein Vergleich der
        // Textmenge vorher/nachher taugt hier nicht: Die Seite traegt oft
        // schon einen langen Verlauf (gemessen: 100.237 Zeichen Eigentext vor
        // dem Senden), in dem eine neue Antwort untergeht. Und ein Warten auf
        // `assistant_message` verbietet sich, weil genau dieser Selektor
        // gesucht wird. Fuer ein Diagnosewerkzeug ist die schlichte Wartezeit
        // die ehrlichere Loesung — sie behauptet kein Signal, das es nicht
        // gibt.
        let _ = &baseline_text;
        let url_jetzt = |backend: &Self| -> String {
            let mut guard = backend.driver.borrow_mut();
            guard
                .as_mut()
                .and_then(|d| d.eval_string("location.href").ok())
                .unwrap_or_default()
        };
        // Perplexity navigiert beim Absenden in einen neuen Thread
        // (`/search/new/<id>` → `/search/<andere-id>`, gemessen 2026-08-23).
        // Wer sofort scannt, liest die Seite VOR der Navigation. Erst auf eine
        // stabile URL warten, dann die Antwort ausschreiben lassen.
        let mut letzte = url_jetzt(self);
        let mut ruhig = 0;
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(500));
            let jetzt = url_jetzt(self);
            if jetzt == letzte {
                ruhig += 1;
                if ruhig >= 6 {
                    break;
                }
            } else {
                letzte = jetzt;
                ruhig = 0;
            }
        }
        let warte: u64 = std::env::var("WEBAGENT_PROBE_WAIT_SECS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(35);
        std::thread::sleep(Duration::from_secs(warte));
        // Ausschreiben lassen, damit der Container seine endgueltige Form hat.
        std::thread::sleep(Duration::from_millis(2500));

        let result = {
            let mut guard = self.driver.borrow_mut();
            let driver = guard
                .as_mut()
                .ok_or_else(|| "Backend nicht gestartet".to_string())?;
            crate::brain_probe::collect_text(driver.as_mut()).map_err(|e| e.to_string())
        };
        let _ = self.stop();
        result
    }

    /// Zwei Abzüge — während der Generierung und danach — und die Differenz.
    ///
    /// Der Stop-Knopf trägt bei manchen Oberflächen **kein** unterscheidendes
    /// Attribut: deepseek rendert Dutzende `div[role=button]` mit identischer
    /// Klasse, ohne Label, Text, id oder title. Statisch ist er dort nicht
    /// findbar — wohl aber an seiner *zeitlichen* Signatur: er ist da, solange
    /// die Antwort läuft, und verschwindet danach.
    ///
    /// Liefert `(waehrend, danach, nur_waehrend)`. Der dritte Teil sind die
    /// Kandidaten, die es nur während der Generierung gab — unter ihnen muss
    /// der Stop-Knopf sein. Verglichen wird über Lage und Größe, weil bei
    /// solchen Oberflächen sonst nichts sie unterscheidet.
    pub fn probe_stop_by_disappearance(
        &mut self,
        headless: bool,
        probe: &str,
    ) -> Result<StopDiff, String> {
        use std::time::{Duration, Instant};

        self.start(headless)?;
        self.dismiss_consent();
        let _ = self.ensure_ready(webagent_core::timeouts::preflight_timeout_secs());

        let baseline = match self.send(probe) {
            Ok(b) => b,
            Err(e) => {
                let _ = self.stop();
                return Err(format!("Probe nicht absendbar: {e}"));
            }
        };

        let assistant_js = self.sel_js("assistant_message", &["div.prose"]);
        let baseline_text = self.baseline_text.borrow().clone();

        let scan = |me: &Self| -> Result<Vec<crate::brain_probe::Candidate>, String> {
            let mut guard = me.driver.borrow_mut();
            let driver = guard
                .as_mut()
                .ok_or_else(|| "Backend nicht gestartet".to_string())?;
            operations::scan_once(driver.as_mut()).map(|(c, _)| c)
        };

        // Phase 1: warten bis die Antwort läuft, dann Abzug.
        let deadline = Instant::now() + webagent_core::timeouts::surface_startup_deadline();
        let mut running = false;
        while Instant::now() < deadline {
            let (count, text, _) = self.probe_generation(&assistant_js, "[]", -1);
            if count > baseline || (!text.trim().is_empty() && text != baseline_text) {
                running = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        if !running {
            let _ = self.stop();
            return Err("kein Antwort-Signal — ohne laufende Generierung kein Vergleich".into());
        }
        // Warten, bis die Oberfläche fertig gerendert ist — nicht bloß eine
        // feste Pause. Gemessen an zai: ein Abzug 1,2 s nach dem ersten Signal
        // sah 21 sichtbare Elemente, der Abzug danach 203. Ein Vergleich
        // zwischen einer halb aufgebauten und einer fertigen Seite meldet
        // Hunderte „Unterschiede" und keinen davon brauchbar.
        //
        // Kriterium: zwei aufeinanderfolgende Abzüge mit gleicher Anzahl
        // sichtbarer Elemente. Danach ist der Aufbau stabil.
        let mut during = scan(self)?;
        let stable_until = Instant::now() + webagent_core::timeouts::surface_stable_grace();
        loop {
            std::thread::sleep(Duration::from_millis(700));
            let next = scan(self)?;
            let a = during.iter().filter(|c| c.visible).count();
            let b = next.iter().filter(|c| c.visible).count();
            during = next;
            if a == b || Instant::now() >= stable_until {
                break;
            }
        }

        // Phase 2: warten bis der Text stillsteht, dann erneut.
        let mut last = String::new();
        let mut stable_since = Instant::now();
        let deadline2 = Instant::now() + webagent_core::timeouts::surface_stable_deadline();
        while Instant::now() < deadline2 {
            let (_, text, _) = self.probe_generation(&assistant_js, "[]", -1);
            if !text.is_empty() && text == last {
                if stable_since.elapsed() >= webagent_core::timeouts::surface_stable_hold() {
                    break;
                }
            } else {
                stable_since = Instant::now();
                last = text;
            }
            std::thread::sleep(Duration::from_millis(400));
        }
        std::thread::sleep(Duration::from_millis(1500));
        let after = scan(self)?;
        let _ = self.stop();

        // Die Identität über Lage/Größe und die beiden Muster (Verschwinden +
        // Verwandlung) sind in `brain_probe.rs` als reine Rechnung, damit sie
        // ohne Browser testbar sind.
        let candidates = crate::brain_probe::stop_diff_candidates(&during, &after);
        Ok((during, after, candidates))
    }

    /// Composer-/Assistant-Selektoren und Cloudflare, und schließt wieder. Deckt
    /// Selektor-Drift auf, die `doctor` (read-only) nicht sehen kann.
    pub fn live_diagnose(&mut self, headless: bool) -> Result<LiveDiagnosis, String> {
        self.live_diagnose_with_shot(headless, false)
            .map(|(d, _)| d)
    }

    /// Diagnose und optional ein Bildschirmfoto in **einer** Sitzung.
    ///
    /// Vorher brauchte die Startübersicht einen Browserstart und die
    /// Bilderwand einen zweiten — bei acht Brains also sechzehn. Beides liest
    /// denselben Zustand derselben Seite; es einmal zu öffnen genügt.
    pub fn live_diagnose_with_shot(
        &mut self,
        headless: bool,
        with_shot: bool,
    ) -> Result<(LiveDiagnosis, Option<Vec<u8>>), String> {
        self.start(headless)?;
        self.dismiss_consent();
        let session_state = self.ensure_ready(webagent_core::timeouts::preflight_timeout_secs())?;
        if session_state == SessionState::Error {
            // Early Return darf keinen Browser zuruecklassen.
            let _ = self.stop();
            return Err(format!(
                "[preflight] {}://{}: WebView-Verbindung tot",
                self.brain_id, self.url
            ));
        }
        // ensure_ready parkt oft sofort; geparkte NOACTIVATE-Tiles zeigen dann
        // keinen Composer (mistral /work). Vor dem Sichtbarkeits-Snapshot wecken
        // und kurz auf den Editor warten — sonst ist diagnose dauerhaft rot,
        // obwohl der spaetere Send-Pfad denselben Composer findet.
        if !self.any_visible("composer") {
            for _ in 0..20 {
                self.wake_renderer();
                if self.any_visible("composer") {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        } else {
            self.wake_renderer();
        }
        let result = {
            let mut guard = self.driver.borrow_mut();
            let driver = guard
                .as_mut()
                .ok_or_else(|| "Backend nicht gestartet".to_string())?;
            operations::live_diagnose_with_shot(
                driver.as_mut(),
                &self.selectors,
                &self.brain_id,
                session_state,
                with_shot,
            )
        };
        let mut result = result?;
        if result.0.logged_in {
            if let Some(label) = self.account_label() {
                result.0.email = Some(label);
            }
        }
        let _ = self.stop();
        Ok(result)
    }
}

#[cfg(test)]
mod image_generation_tests {
    use super::is_terminal_image_generation_error;

    #[test]
    fn image_generation_quota_messages_are_terminal() {
        assert!(is_terminal_image_generation_error(
            "You've hit the Free plan limit for image generations requests."
        ));
        assert!(is_terminal_image_generation_error(
            "Du kannst vorerst keine weiteren Bilder erstellen. Upgrade dein Abo."
        ));
        assert!(!is_terminal_image_generation_error(
            "Your image is being generated."
        ));
    }
}

#[cfg(test)]
mod wake_renderer_tests {
    use super::WebBrainBackend;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    fn backend_with(state: MockPageState) -> WebBrainBackend {
        let backend = WebBrainBackend::from_config("chatgpt").expect("chatgpt config");
        backend.attach_page_driver(Box::new(MockPageDriver::new(state)));
        backend
    }

    #[test]
    fn wake_renderer_moves_pointer() {
        let state = MockPageState::new().on_eval("1", json!(1));
        let backend = backend_with(state.clone());
        assert_eq!(state.move_pointer_calls(), 0);
        backend.wake_renderer();
        // Drei Nudges pro Wake (Pfad statt Einzelpunkt).
        assert_eq!(state.move_pointer_calls(), 3);
        backend.wake_renderer();
        assert_eq!(state.move_pointer_calls(), 6);
        let coords = state.move_pointer_coords();
        assert_eq!(coords.len(), 6);
        for (x, y) in &coords {
            assert!(
                (*x == 1.0 || *x == 2.0 || *x == 8.0 || *x == 12.0)
                    && (*y == 1.0 || *y == 2.0 || *y == 8.0 || *y == 12.0),
                "unexpected wake coordinate ({x},{y})"
            );
        }
    }

    #[test]
    fn ensure_ready_wakes_renderer_in_startup_loop() {
        // Kaltstart-Regression: `ensure_ready` muss den Renderer anstossen,
        // bevor es den Seitenzustand pollt (Fehlerbild 33). Ohne registrierte
        // Evals meldet `session_state` Error; die Schleife laeuft dennoch einmal.
        use webagent_core::brain::BrainBackend as _;
        let state = MockPageState::new();
        let mut backend = backend_with(state.clone());
        assert_eq!(state.move_pointer_calls(), 0);
        let _ = backend.ensure_ready(0.2);
        assert!(
            state.move_pointer_calls() >= 1,
            "ensure_ready hat den Renderer nicht angestossen"
        );
    }

    #[test]
    #[allow(deprecated)]
    fn wake_offscreen_renderer_aliases_wake_renderer() {
        let state = MockPageState::new();
        let backend = backend_with(state.clone());
        backend.wake_offscreen_renderer();
        assert_eq!(
            state.move_pointer_calls(),
            3,
            "deprecated alias must still nudge the renderer"
        );
    }

    #[test]
    fn press_enter_wakes_renderer_before_key() {
        let state = MockPageState::new().on_eval("1", json!(1));
        let backend = backend_with(state.clone());
        assert_eq!(state.move_pointer_calls(), 0);
        backend.press_enter().expect("press_enter");
        assert!(
            state.move_pointer_calls() >= 1,
            "press_enter must call wake_renderer (move_pointer) before the key"
        );
    }

    #[test]
    fn click_first_wakes_renderer_before_click() {
        // Empty selector list still goes through click_first → wake first.
        let state = MockPageState::new();
        let backend = backend_with(state.clone());
        let _ = backend.click_first("definitely_missing_selector_key");
        assert!(
            state.move_pointer_calls() >= 1,
            "click_first must wake_renderer even when the selector misses"
        );
    }

    #[test]
    fn ensure_renderer_responsive_fails_loudly_when_cdp_dead() {
        let state = MockPageState::new(); // no script for "1"
        let backend = backend_with(state);
        let err = backend
            .ensure_renderer_responsive()
            .expect_err("dead CDP must fail");
        assert!(
            err.contains("renderer_unresponsive"),
            "expected renderer_unresponsive marker, got: {err}"
        );
    }
}
