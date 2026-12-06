//! DOM probe scripts executed in the page.

/// JS, das die Bedienelemente der Seite einsammelt.
///
/// Sammelt bewusst grob und filtert erst in Rust: was ein Knopf bedeutet,
/// entscheidet sich an Beschriftungen in mehreren Sprachen, und diese Logik
/// gehoert an eine testbare Stelle — nicht in einen String, den kein Test je
/// ausfuehrt.
pub const PROBE_SCRIPT: &str = r#"
(() => {
  const out = [];
  const sel = [
    'button', 'a[href]', '[role=button]', '[role=menuitem]', '[role=option]',
    '[role=switch]', '[role=radio]', '[role=tab]', 'textarea',
    'input[type=text]', '[contenteditable=true]'
  ].join(', ');
  for (const el of document.querySelectorAll(sel)) {
    const r = el.getBoundingClientRect();
    out.push({
      tag: el.tagName.toLowerCase(),
      role: el.getAttribute('role') || '',
      aria_label: el.getAttribute('aria-label') || '',
      text: (el.innerText || el.textContent || '').trim().slice(0, 80),
      placeholder: el.getAttribute('placeholder') || '',
      test_id: el.getAttribute('data-testid') || '',
      id: el.id || '',
      title: el.getAttribute('title') || '',
      class: (typeof el.className === 'string' ? el.className : '').trim().slice(0, 400),
      contenteditable: el.getAttribute('contenteditable') === 'true',
      disabled: el.disabled === true || el.getAttribute('aria-disabled') === 'true',
      visible: r.width > 0 && r.height > 0,
      x: Math.round(r.left),
      y: Math.round(r.top),
      w: Math.round(r.width),
      h: Math.round(r.height)
    });
  }
  return out;
})()
"#;

/// Sammelt TEXTCONTAINER statt Bedienelemente.
///
/// [`PROBE_SCRIPT`] sieht nur Interaktives — `button`, `a[href]`, `role=*`,
/// Eingabefelder. Ein Antwortbereich ist nichts davon, deshalb kann `probe`
/// einen `assistant_message`-Selektor prinzipiell nicht finden, fuer kein
/// Brain. Genau daran scheiterte die Vermessung von perplexity am 2026-08-23:
/// Das Brain antwortete sichtbar, der Scan meldete den Container nie, und der
/// Relay-Lauf wartete bis zum Timeout auf Text, den er nicht sehen konnte.
///
/// Die Heuristik ist bewusst grob: Blattnahe Elemente mit spuerbar Text, ohne
/// interaktive Rolle. Was davon der Antwortcontainer ist, entscheidet ein
/// Mensch beim Lesen der Ausgabe — das Skript liefert die Kandidatenliste,
/// nicht das Urteil.
pub const TEXT_PROBE_SCRIPT: &str = r#"
(() => {
  const out = [];
  const skip = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEXTAREA', 'BUTTON', 'A', 'INPUT']);
  for (const el of document.querySelectorAll('div, p, article, section, main, li, span')) {
    if (skip.has(el.tagName)) { continue; }
    // Nur echte Eingabe- und Knopfflaechen ausschliessen. Ein Antwortbereich
    // liegt bei manchen Oberflaechen INNERHALB eines klickbaren Containers
    // (Perplexity macht Antwortkarten anfassbar) — wer auf `a[href]` oder
    // `[role=button]` filtert, wirft genau den gesuchten Text weg.
    if (el.closest('button, [contenteditable=true]')) { continue; }
    const text = (el.innerText || '').trim();
    // Schwelle bewusst niedrig: Eine Antwort auf eine Testfrage ist KURZ
    // ("BEREIT"). Mit 40 Zeichen Mindestlaenge warf der erste Wurf genau den
    // gesuchten Container weg und zeigte nur die langen eigenen Prompts —
    // eine Suche, die ihr Ziel per Konstruktion nicht finden konnte.
    if (text.length < 3) { continue; }
    const r = el.getBoundingClientRect();
    if (r.width < 20 || r.height < 8) { continue; }
    let eigen = 0;
    for (const kind of el.childNodes) {
      if (kind.nodeType === 3) { eigen += (kind.textContent || '').trim().length; }
    }
    // Elternkette mitgeben: Bei zeilenweise gerenderten Antworten traegt das
    // einzelne Element (Perplexity: `p.my-2` je Zeile) den Text, der SELEKTOR
    // muss aber den umschliessenden Container treffen. Ohne die Kette sieht
    // man die Blaetter und nie den Ast.
    const eltern = [];
    let auf = el.parentElement;
    for (let i = 0; i < 3 && auf; i++) {
      const k = (typeof auf.className === 'string' ? auf.className : '').trim().split(/\s+/)[0] || '';
      eltern.push(auf.tagName.toLowerCase() + (auf.id ? '#' + auf.id : (k ? '.' + k : '')));
      auf = auf.parentElement;
    }
    out.push({
      tag: el.tagName.toLowerCase(),
      id: el.id || '',
      test_id: el.getAttribute('data-testid') || '',
      role: el.getAttribute('role') || '',
      parents: eltern.join(' < '),
      class: (typeof el.className === 'string' ? el.className : '').trim().slice(0, 200),
      len: text.length,
      own_text: eigen,
      kids: el.children.length,
      text: text.slice(0, 120),
      y: Math.round(r.top),
      h: Math.round(r.height)
    });
  }
  // Zwei Sichten, weil eine nicht reicht: Nach Textmenge sortiert dominieren
  // die eigenen Prompts (sie sind laenger als jede Antwort), nach Position
  // sortiert steht die JUENGSTE Antwort unten. Beides zusammen zeigt den
  // Antwortcontainer auch dann, wenn er kurz ist.
  const nachText = [...out].sort((a, b) => b.own_text - a.own_text);
  const nachLage = [...out].sort((a, b) => b.y - a.y);
  const gesehen = new Set();
  const misch = [];
  for (const el of [...nachLage.slice(0, 14), ...nachText.slice(0, 14)]) {
    const key = el.tag + '|' + el.class + '|' + el.y + '|' + el.len;
    if (gesehen.has(key)) { continue; }
    gesehen.add(key);
    misch.push(el);
  }
  return misch;
})()
"#;
