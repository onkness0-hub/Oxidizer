/* Oxidizer — интерфейс. Работает внутри WebView2 (wry): команды уходят через
   window.ipc.postMessage, ответы приходят в window.__oxReceive(kind, payload). */
(function () {
  'use strict';

  // ------------------------------------------------------------------ icons
  const ICONS = {
    gpu: '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="2.5" y="6" width="19" height="12" rx="2.5"/><circle cx="9" cy="12" r="2.6"/><path d="M15 9.5h4M15 12h4M15 14.5h2.5M6 18v2.5M17 18v2.5"/></svg>',
    cpu: '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="6.5" y="6.5" width="11" height="11" rx="2"/><rect x="9.5" y="9.5" width="5" height="5" rx="1"/><path d="M9 3v3.5M12 3v3.5M15 3v3.5M9 17.5V21M12 17.5V21M15 17.5V21M3 9h3.5M3 12h3.5M3 15h3.5M17.5 9H21M17.5 12H21M17.5 15H21"/></svg>',
    ram: '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="2.5" y="7" width="19" height="10" rx="2"/><path d="M6 10v4M9 10v4M12 10v4M15 10v4M18 10v4M6 17v2.5M18 17v2.5"/></svg>',
    display: '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="2.5" y="4.5" width="19" height="12.5" rx="2"/><path d="M8.5 20.5h7M12 17v3.5"/></svg>',
    rust: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2.8 20 7.4v9.2L12 21.2 4 16.6V7.4Z"/><circle cx="12" cy="12" r="3.2"/><path d="M12 2.8v3.4M20 7.4l-3 1.7M20 16.6l-3-1.7M12 21.2v-3.4M4 16.6l3-1.7M4 7.4l3 1.7"/></svg>',
    shield: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2.8 19.5 6v6c0 4.6-3.1 7.8-7.5 9.2C7.6 19.8 4.5 16.6 4.5 12V6Z"/><path d="m8.7 12.2 2.2 2.3 4.5-4.6"/></svg>',
    play: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5.2v13.6L19.5 12Z"/></svg>',
  };
  const BLOCK_ICONS = {
    search: '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="10.8" cy="10.8" r="6.3"/><path d="m15.6 15.6 4.6 4.6"/></svg>',
    bad: '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="m9 9 6 6M15 9l-6 6"/></svg>',
    warn: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3.4 21.5 20h-19Z"/><path d="M12 9.5v4.8M12 17.1v.2"/></svg>',
    lock: '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="4.5" y="10.5" width="15" height="10" rx="2.5"/><path d="M8 10.5V8a4 4 0 0 1 8 0v2.5M12 14.5v2.5"/></svg>',
    key: '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="8" cy="15.5" r="3.8"/><path d="M10.8 12.8 19 4.5M16 7.5l2.3 2.3M13.5 10l2 2"/></svg>',
  };

  const NOTE_META = { ok: ['✓', 'ok'], warn: ['!', 'warn'], bad: ['✕', 'bad'], tip: ['i', 'tip'] };
  const TAG_LABEL = { fps: 'FPS', vram: 'VRAM', latency: 'ОТКЛИК' };
  const RELEASES_URL = 'https://github.com/onkness0-hub/Oxidizer/releases';

  const state = {
    snap: null,
    screen: 'loading',
    busy: false,
    outcome: null,
    block: null,
    work: { active: false, step: 0, startedAt: 0, advanceTimer: null, replyTimer: null, pending: null },
    autoStart: false,
    updateUrl: '',
    toastTimer: null,
  };

  const $ = (id) => document.getElementById(id);

  function esc(v) {
    return String(v == null ? '' : v).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  }

  function send(obj) {
    try { window.ipc.postMessage(JSON.stringify(obj)); }
    catch (e) { console.error('IPC недоступен', e); }
  }

  // ------------------------------------------------------------ formatting
  function plural(n, one, few, many) {
    const a = Math.abs(Number(n) || 0) % 100;
    const b = a % 10;
    if (a > 10 && a < 20) return many;
    if (b > 1 && b < 5) return few;
    if (b === 1) return one;
    return many;
  }

  function fmtGb(mb) {
    const n = Number(mb) || 0;
    if (n <= 0) return '—';
    const gb = n / 1024;
    const rounded = Math.round(gb);
    if (rounded > 0 && Math.abs(gb - rounded) / rounded <= 0.06) return rounded + ' ГБ';
    return gb.toFixed(1).replace('.', ',') + ' ГБ';
  }

  function fmtDate(unixSeconds) {
    const n = Number(unixSeconds) || 0;
    if (!n) return '—';
    try {
      return new Date(n * 1000).toLocaleString('ru-RU', {
        day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit',
      });
    } catch (e) { return '—'; }
  }

  function shortGpu(name) {
    return String(name || 'Видеокарта')
      .replace(/NVIDIA\s+/gi, ' ')
      .replace(/AMD\s+/gi, ' ')
      .replace(/Intel\(R\)\s+/gi, ' ')
      .replace(/Intel\s+/gi, ' ')
      .replace(/GeForce\s+/gi, ' ')
      .replace(/\(R\)|\(TM\)|\(tm\)/g, ' ')
      .replace(/\s+/g, ' ')
      .trim() || 'Видеокарта';
  }

  function cleanCpu(name) {
    return String(name || 'Процессор').replace(/\(R\)|\(TM\)|\(tm\)/g, '').replace(/\s+/g, ' ').trim();
  }

  function baseName(path) {
    const s = String(path || '');
    const i = Math.max(s.lastIndexOf('\\'), s.lastIndexOf('/'));
    return i >= 0 ? s.slice(i + 1) : s;
  }

  // ------------------------------------------------------------- работа
  const WORK_STEPS = [
    ['Сканируем железо', 'Процессор, ОЗУ, видеокарта, дисплей'],
    ['Читаем лог движка Ferrite', 'Vulkan-видеокарта, VRAM, параметры запуска'],
    ['Анализируем client.cfg', 'Сверяем параметры с таблицей New Engine'],
    ['Считаем профиль под железо', 'Уровень GPU, запас VRAM, цель по FPS'],
    ['Бэкап и запись конфига', 'Атомарная запись client.cfg при закрытой игре'],
  ];

  function clearWorkTimers() {
    const w = state.work;
    clearInterval(w.advanceTimer);
    clearTimeout(w.replyTimer);
    w.advanceTimer = null;
    w.replyTimer = null;
    w.active = false;
    w.pending = null;
  }

  function renderSteps() {
    const w = state.work;
    const html = WORK_STEPS.map(([name, hint], i) => {
      const cls = i < w.step ? 'done' : (i === w.step ? 'active' : '');
      const mark = i < w.step ? '✓' : String(i + 1).padStart(2, '0');
      return '<li class="step ' + cls + '"><span class="step-dot">' + mark + '</span>' +
        '<div class="step-body"><span class="step-name">' + esc(name) + '</span>' +
        '<span class="step-hint">' + esc(hint) + '</span></div></li>';
    }).join('');
    const el = $('workSteps');
    if (el) el.innerHTML = html;
  }

  function startWorking() {
    clearWorkTimers();
    const w = state.work;
    w.active = true;
    w.step = 0;
    w.startedAt = performance.now();
    w.pending = null;
    renderSteps();
    showScreen('working');
    w.advanceTimer = setInterval(() => {
      if (!w.active || w.pending) return;
      if (w.step < WORK_STEPS.length - 1) { w.step += 1; renderSteps(); }
      else { clearInterval(w.advanceTimer); w.advanceTimer = null; }
    }, 520);
  }

  function workComplete(action) {
    const w = state.work;
    if (!w.active || w.pending) return;
    w.pending = action;
    clearInterval(w.advanceTimer);
    w.advanceTimer = null;
    const wait = Math.max(0, 1250 - (performance.now() - w.startedAt));
    w.replyTimer = setTimeout(() => {
      w.step = WORK_STEPS.length - 1;
      renderSteps();
      w.replyTimer = setTimeout(() => {
        const act = w.pending;
        w.active = false;
        w.pending = null;
        w.replyTimer = null;
        if (act) act();
      }, 280);
    }, wait);
  }

  // ------------------------------------------------------ экраны и состояние
  function showScreen(name) {
    state.screen = name;
    const map = [['screenLoading', 'loading'], ['screenStart', 'start'], ['screenWorking', 'working'], ['screenResult', 'result'], ['screenBlocked', 'blocked']];
    map.forEach(([id, n]) => { const el = $(id); if (el) el.hidden = n !== name; });
    const main = $('main');
    if (main) main.scrollTop = 0;
  }

  function refreshChrome() {
    const badge = $('engineBadge');
    if (!badge) return;
    const r = state.snap && state.snap.rust;
    badge.hidden = !(r && r.found && r.variant === 'new_engine');
  }

  function autoBlocker(snap) {
    if (!snap || !snap.rust || !snap.rust.found) return { code: 'not_found' };
    const r = snap.rust;
    if (r.variant === 'legacy') return { code: 'legacy_engine' };
    if (r.variant !== 'new_engine') return { code: 'unsupported_engine' };
    if (r.gameRunning) return { code: 'game_running' };
    if (!r.configExists) return { code: 'no_config' };
    return null;
  }

  function snapshotFromOutcome(outcome) {
    const base = state.snap || {};
    return Object.assign({}, base, {
      rust: outcome.rust,
      hardware: outcome.hardware,
      log: outcome.log,
      backup: outcome.backup || null,
    });
  }

  function applyBootstrap(snap) {
    state.busy = false;
    const continueAfterClose = state.autoStart;
    state.autoStart = false;
    if (!snap) {
      state.block = { code: 'unknown', message: 'Не удалось получить данные о системе.' };
      renderBlocked();
      showScreen('blocked');
      return;
    }
    state.snap = snap;
    refreshChrome();
    const b = autoBlocker(snap);
    if (b) {
      state.block = b;
      state.outcome = null;
      renderBlocked();
      showScreen('blocked');
    } else {
      state.block = null;
      renderStart();
      showScreen('start');
      // Игрок нажал «Закрыть Rust и продолжить»: после успешного пересканирования
      // сразу запускаем оптимизацию, не заставляя второй раз жать СТАРТ.
      if (continueAfterClose) onStart();
    }
  }

  function handleStartReply(payload) {
    workComplete(function () {
      if (payload && payload.ok && payload.outcome) {
        state.outcome = payload.outcome;
        state.snap = snapshotFromOutcome(payload.outcome);
        state.block = null;
        refreshChrome();
        renderResult();
        showScreen('result');
      } else {
        state.block = (payload && payload.error) || { code: 'unknown', message: 'Неизвестная ошибка.' };
        renderBlocked();
        showScreen('blocked');
      }
    });
  }

  window.__oxReceive = function (kind, payload) {
    switch (kind) {
      case 'bootstrap': applyBootstrap(payload); break;
      case 'start': handleStartReply(payload); break;
      case 'play': handlePlayReply(payload); break;
      case 'rollback': handleRollbackReply(payload); break;
      case 'close_game': handleCloseGameReply(payload); break;
      case 'set_path': handleSetPathReply(payload); break;
      case 'update': handleUpdateReply(payload); break;
      case 'open_url': handleOpenUrlReply(payload); break;
      default: break;
    }
  };

  // ---------------------------------------------------------- экран «СТАРТ»
  function renderStart() {
    const s = state.snap;
    if (!s) return;
    const r = s.rust || {}, hw = s.hardware || {}, log = s.log || {};
    const gpus = hw.gpus || [], displays = hw.displays || [];
    const gpu = gpus.find((g) => g.chosen) || gpus[0] || {};
    const disp = displays.find((d) => d.primary) || displays[0] || {};
    const logPicked = log.pickedGpu || null;
    const isNew = r.found && r.variant === 'new_engine';
    const vramOver = (log.vramOverBudgetMessages || 0) > 0;
    const integrated = gpu.kind === 'integrated' || (logPicked && logPicked.kind === 'integrated');
    const stale = r.staleOptions || [];
    const threads = hw.cpuThreads || 0;
    const backup = s.backup || null;

    const chips = [];
    chips.push(r.found ? '<span class="pill ok">Rust найдена</span>' : '<span class="pill bad">Rust не найдена</span>');
    if (isNew) chips.push('<span class="pill info">New Engine · Ferrite</span>');
    chips.push(r.gameRunning ? '<span class="pill warn">Игра запущена</span>' : '<span class="pill ok">Игра закрыта</span>');
    if (r.configExists) chips.push('<span class="pill ok">client.cfg на месте</span>');
    chips.push(log.found ? '<span class="pill info">Лог Ferrite разобран</span>' : '<span class="pill dim">Лога Ferrite ещё нет</span>');
    if (vramOver) chips.push('<span class="pill warn">VRAM: выход за бюджет ' + esc(String(log.vramOverBudgetMessages)) + ' ' + plural(log.vramOverBudgetMessages, 'раз', 'раза', 'раз') + '</span>');
    if (stale.length) chips.push('<span class="pill warn">Движок игнорирует: ' + esc(stale.join(', ')) + '</span>');

    // --- GPU ---
    let gpuBadge;
    if (integrated) gpuBadge = '<span class="pill bad">встроенная</span>';
    else if (logPicked && gpu.chosen) gpuBadge = '<span class="pill ok">выбрана движком</span>';
    else gpuBadge = '<span class="pill dim">по системе</span>';
    const kindText = gpu.kind === 'discrete' ? 'дискретная' : gpu.kind === 'integrated' ? 'встроенная' : 'тип не определён';
    const gpuSub = [gpu.vendor && gpu.vendor !== 'Другой' ? gpu.vendor : '', kindText].filter(Boolean).join(' · ');

    let gpuKv = '';
    gpuKv += '<div class="kv"><span class="k">Объём VRAM</span><span class="v">' + esc(fmtGb(gpu.vramMb)) +
      (gpu.vramMb ? ' <span class="muted">(' + esc(String(gpu.vramMb)) + ' МиБ)</span>' : '') + '</span></div>';
    if (gpu.driver) {
      gpuKv += '<div class="kv"><span class="k">Драйвер</span><span class="v">' + esc(gpu.driver) +
        (gpu.driverDate ? ' · ' + esc(gpu.driverDate) : '') + '</span></div>';
    }
    gpuKv += '<div class="kv"><span class="k">Vulkan</span><span class="v">' + esc(gpu.vulkan || '—') + '</span></div>';
    if (logPicked) {
      const pKind = logPicked.kind === 'integrated' ? 'встроенная' : 'дискретная';
      gpuKv += '<div class="kv"><span class="k">В логе Ferrite</span><span class="v">выбрана движком · ' + esc(pKind) +
        ' · ' + esc(String(logPicked.vramMb || 0)) + ' МиБ · Vulkan ' + esc(logPicked.vulkan || '—') + '</span></div>';
    }

    let gpuWarn = '';
    if (integrated) {
      gpuWarn = '<div class="warn-line bad"><span>Rust работает на встроенной графике. New Engine целиком опирается на GPU — переключи RustClient.exe на дискретную видеокарту в «Параметрах графики» Windows или в панели NVIDIA/AMD.</span></div>';
    } else if (logPicked && /below/i.test(logPicked.status || '')) {
      gpuWarn = '<div class="warn-line bad"><span>Лог движка: «' + esc(logPicked.status) + '» — видеокарта ниже минимума New Engine. Oxidizer выставит самые лёгкие настройки, но стабильный FPS не гарантирован.</span></div>';
    } else if (vramOver) {
      const detail = (log.lastOverBudgetUsedMb && log.lastOverBudgetTotalMb)
        ? ' (' + esc(String(log.lastOverBudgetUsedMb)) + ' из ' + esc(String(log.lastOverBudgetTotalMb)) + ' МиБ)'
        : '';
      gpuWarn = '<div class="warn-line"><span>В прошлых сессиях движок выходил за бюджет VRAM' + detail +
        '. Oxidizer ужмёт дальность, облака, воду и фильтрацию.</span></div>';
    } else if (gpu.vramMb > 0 && gpu.vramMb <= 4600) {
      gpuWarn = '<div class="warn-line"><span>До 4 ГБ VRAM — узкое место New Engine. Профиль будет с VRAM-режимом: меньше дальность, облака и вода.</span></div>';
    }

    // --- Rust ---
    const engineMain = isNew ? 'New Engine (Ferrite)' : (r.engineLabel || 'Движок не определён');
    const engineSub = [r.manifestName || 'Rust', r.buildId ? 'сборка ' + r.buildId : '', r.betaKey ? 'ветка ' + r.betaKey : ''].filter(Boolean).join(' · ');
    let rustKv = '';
    rustKv += '<div class="kv"><span class="k">Папка</span><span class="v mono">' + esc(r.rustDir || '—') + '</span></div>';
    rustKv += '<div class="kv"><span class="k">Конфиг</span><span class="v mono">' + esc(r.configPath || '—') + '</span></div>';
    if (log.found) {
      const logEngine = [log.branch || '', log.version || ''].filter(Boolean).join(' · ') || '—';
      rustKv += '<div class="kv"><span class="k">Движок в логе</span><span class="v">' + esc(logEngine) +
        (log.changeset ? ' · changeset ' + esc(log.changeset) : '') + '</span></div>';
    }
    rustKv += '<div class="kv"><span class="k">Параметры запуска</span><span class="v">' +
      (r.launchOptions ? esc(r.launchOptions) : '<span class="muted">не заданы</span>') + '</span></div>';
    let rustWarn = '';
    if (stale.length) {
      rustWarn = '<div class="warn-line"><span>New Engine не понимает ' + esc(stale.join(', ')) +
        ' — в логе движок пишет «Command not found». Oxidizer параметры запуска не меняет: лишнее можно убрать самому в Steam → Свойства Rust → Параметры запуска.</span></div>';
    }

    // --- CPU ---
    let cpuKv = '<div class="kv"><span class="k">Потоков CPU</span><span class="v">' + esc(String(threads || '—')) + '</span></div>';
    if (hw.os) cpuKv += '<div class="kv"><span class="k">ОС</span><span class="v">' + esc(hw.os) + '</span></div>';
    if (hw.model) cpuKv += '<div class="kv"><span class="k">Компьютер</span><span class="v">' + esc(hw.model) + '</span></div>';

    // --- RAM ---
    let ramKv = '';
    ramKv += '<div class="kv"><span class="k">Всего</span><span class="v">' + esc(fmtGb(hw.ramMb)) +
      (hw.ramMb ? ' <span class="muted">(' + esc(String(hw.ramMb)) + ' МБ)</span>' : '') + '</span></div>';
    ramKv += '<div class="kv"><span class="k">Свободно сейчас</span><span class="v">' + esc(fmtGb(hw.ramAvailMb)) +
      (hw.ramAvailMb ? ' <span class="muted">(' + esc(String(hw.ramAvailMb)) + ' МБ)</span>' : '') + '</span></div>';
    const ramWarn = (hw.ramMb > 0 && hw.ramMb < 15000)
      ? '<div class="warn-line"><span>Меньше 15 ГБ ОЗУ: Oxidizer ограничит уровень профиля, чтобы игра не упиралась в память.</span></div>'
      : '';

    // --- Display ---
    let dispKv = '';
    if (disp.refresh) dispKv += '<div class="kv"><span class="k">Частота</span><span class="v">' + esc(String(disp.refresh)) + ' Гц</span></div>';
    dispKv += '<div class="kv"><span class="k">Устройство</span><span class="v">' + (hw.isLaptop ? 'ноутбук' : 'ПК / десктоп') + '</span></div>';
    if (displays.length > 1) dispKv += '<div class="kv"><span class="k">Активных экранов</span><span class="v">' + esc(String(displays.length)) + '</span></div>';

    // --- Backup bar ---
    let backupText;
    if (backup) {
      backupText = 'Последний бэкап: «' + esc(backup.tierName) + '» от ' + esc(fmtDate(backup.createdAt)) +
        ' · изменений: ' + esc(String(backup.changesCount)) + (backup.gpu ? ' · ' + esc(backup.gpu) : '');
    } else {
      backupText = 'Перед первой записью Oxidizer сам создаст резервную копию <code>client.cfg</code> — её можно будет вернуть одной кнопкой.';
    }

    const tierChip = log.found
      ? 'лог Ferrite разобран'
      : 'лога Ferrite нет — профиль по системным данным';

    $('startContent').innerHTML =
      '<div class="start-hero card">' +
        '<div>' +
          '<div class="eyebrow">Автоматический оптимизатор настроек Rust</div>' +
          '<h1 class="hero-title">Rust под твоё железо — <span>без ручных пресетов</span></h1>' +
          '<p class="hero-lead">Один клик: Oxidizer определит видеокарту и запас VRAM, разберёт лог Ferrite и сам подберёт параметры <code>client.cfg</code> под New Engine. Перед записью — резервная копия, после неё — кнопка «ИГРАТЬ».</p>' +
          '<div class="hero-chips">' + chips.join('') + '</div>' +
        '</div>' +
        '<div class="start-cta">' +
          '<button type="button" class="btn-start" id="btnStart" data-action="start">' +
            '<span class="btn-start-title">СТАРТ</span>' +
            '<span class="btn-start-sub">Настроить Rust под это железо</span>' +
          '</button>' +
          '<div class="cta-meta">≈ 3 секунды · бэкап client.cfg автоматически</div>' +
        '</div>' +
      '</div>' +

      '<div class="section-head"><h2 class="section-title">Что увидел Oxidizer</h2><span class="section-count">' + esc(tierChip) + '</span></div>' +
      '<div class="hw-grid">' +

        '<div class="hw-card card span-6">' +
          '<div class="hw-head"><div class="hw-kind"><span class="hw-icon">' + ICONS.gpu + '</span>Видеокарта</div>' + gpuBadge + '</div>' +
          '<div class="hw-main">' + esc(gpu.name || 'Видеокарта не определена') + '</div>' +
          '<div class="hw-sub">' + esc(gpuSub || 'тип не определён') + '</div>' +
          '<div class="kv-list">' + gpuKv + '</div>' + gpuWarn +
        '</div>' +

        '<div class="hw-card card span-6">' +
          '<div class="hw-head"><div class="hw-kind"><span class="hw-icon">' + ICONS.rust + '</span>Rust · движок</div>' +
            (isNew ? '<span class="pill ok">найдена</span>' : '<span class="pill warn">проверь</span>') + '</div>' +
          '<div class="hw-main">' + esc(engineMain) + '</div>' +
          '<div class="hw-sub">' + esc(engineSub) + '</div>' +
          '<div class="kv-list">' + rustKv + '</div>' + rustWarn +
        '</div>' +

        '<div class="hw-card card span-4">' +
          '<div class="hw-head"><div class="hw-kind"><span class="hw-icon blue">' + ICONS.cpu + '</span>Процессор</div></div>' +
          '<div class="hw-main">' + esc(cleanCpu(hw.cpuName)) + '</div>' +
          '<div class="kv-list">' + cpuKv + '</div>' +
        '</div>' +

        '<div class="hw-card card span-4">' +
          '<div class="hw-head"><div class="hw-kind"><span class="hw-icon green">' + ICONS.ram + '</span>Оперативная память</div></div>' +
          '<div class="hw-main">' + esc(fmtGb(hw.ramMb)) + ' ОЗУ</div>' +
          '<div class="kv-list">' + ramKv + '</div>' + ramWarn +
        '</div>' +

        '<div class="hw-card card span-4">' +
          '<div class="hw-head"><div class="hw-kind"><span class="hw-icon violet">' + ICONS.display + '</span>Дисплей</div></div>' +
          '<div class="hw-main">' + (disp.width ? esc(String(disp.width)) + '×' + esc(String(disp.height)) : '—') + '</div>' +
          '<div class="hw-sub">' + (disp.refresh ? esc(String(disp.refresh)) + ' Гц' : 'частота неизвестна') +
            (disp.name ? ' · ' + esc(disp.name) : '') + '</div>' +
          '<div class="kv-list">' + dispKv + '</div>' +
        '</div>' +

      '</div>' +

      '<div class="backup-bar card">' +
        '<div class="b-left">' + ICONS.shield + '<span>' + backupText + '</span></div>' +
        '<div style="display:flex;gap:8px;flex-wrap:wrap">' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="open-backups">Папка бэкапов</button>' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="open-game-folder">Папка Rust</button>' +
        '</div>' +
      '</div>' +
      '<div class="cta-meta" style="margin-top:12px">Oxidizer v' + esc(s.version || '') +
        ' · не связан с Facepunch Studios и Valve · правки только в client.cfg при закрытой игре · ' +
        '<button type="button" class="link-inline" data-action="check-update">Проверить обновления</button></div>';
  }

  // -------------------------------------------------------- экран результата
  function renderResult() {
    const o = state.outcome;
    if (!o) return;
    const p = o.plan, r = o.rust || {}, hw = o.hardware || {}, log = o.log || {};
    const gpus = hw.gpus || [], displays = hw.displays || [];
    const gpu = gpus.find((g) => g.chosen) || gpus[0] || {};
    const disp = displays.find((d) => d.primary) || displays[0] || {};
    const backup = o.backup || null;
    const applied = o.status === 'applied';
    const changes = p.changes || [], notes = p.notes || [];
    const lvl = p.verdict.level === 'bad' ? 'bad' : p.verdict.level === 'warn' ? 'warn' : 'ok';
    const tierNum = Number(p.tier.index) || 0;
    const tierPct = Math.round(((tierNum + 1) / 5) * 100);
    const stale = r.staleOptions || [];

    const statusChip = applied
      ? '<span class="chip ok">Профиль применён</span>'
      : '<span class="chip info">Настройки уже оптимальны</span>';
    const engineChip = '<span class="chip dim">NEW ENGINE · FERRITE</span>';

    const metaItems = [
      ['GPU', shortGpu(gpu.name) + (gpu.vramMb ? ' · ' + fmtGb(gpu.vramMb) : '')],
      ['CPU', cleanCpu(hw.cpuName)],
      ['RAM', fmtGb(hw.ramMb)],
      ['Экран', disp.width ? (disp.width + '×' + disp.height + (disp.refresh ? ' · ' + disp.refresh + ' Гц' : '')) : '—'],
    ];
    const metaChips = metaItems.map(([k, v]) =>
      '<span class="meta-chip"><b>' + esc(k) + '</b><span>' + esc(v) + '</span></span>').join('');

    // --- список изменений ---
    let changesHtml;
    if (changes.length === 0) {
      changesHtml = '<div class="card empty-changes">' +
        '<div class="empty-icon"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m5.5 12.6 4.2 4.2 8.8-9.4"/></svg></div>' +
        '<div><div class="empty-title">Менять нечего — все параметры уже соответствуют железу</div>' +
        '<div class="empty-text">Oxidizer проверил ' + esc(String(p.analyzed)) + ' ' + plural(p.analyzed, 'параметр', 'параметра', 'параметров') +
        ' New Engine и не нашёл ни одного, который стоит снизить или поправить. После обновления игры или драйвера нажми «Пересканировать» и снова «СТАРТ».</div></div>' +
      '</div>';
    } else {
      const rows = changes.map((c) => {
        const tagCls = c.tag === 'vram' ? 'tag-vram' : c.tag === 'latency' ? 'tag-latency' : 'tag-fps';
        const tagTxt = TAG_LABEL[c.tag] || 'FPS';
        return '<div class="change-row">' +
          '<span class="change-tag ' + tagCls + '">' + esc(tagTxt) + '</span>' +
          '<div class="change-main">' +
            '<div class="change-head"><span class="change-label">' + esc(c.label) + '</span>' +
            '<code class="change-key">' + esc(c.key) + '</code></div>' +
            '<div class="change-reason">' + esc(c.reason) + '</div>' +
          '</div>' +
          '<div class="change-values"><span class="val-old">' + esc(c.from) + '</span>' +
          '<span class="val-arrow">→</span><span class="val-new">' + esc(c.to) + '</span></div>' +
        '</div>';
      }).join('');
      changesHtml = '<div class="card changes-card">' + rows + '</div>';
    }

    // --- диагностика ---
    let notesHtml = '';
    if (notes.length) {
      const cards = notes.map((n) => {
        const meta = NOTE_META[n.kind] || NOTE_META.tip;
        return '<div class="note ' + meta[1] + '"><div class="note-icon" aria-hidden="true">' + meta[0] + '</div>' +
          '<div class="note-body"><div class="note-title">' + esc(n.title) + '</div>' +
          '<div class="note-text">' + esc(n.text) + '</div></div></div>';
      }).join('');
      notesHtml = '<div class="section-head"><h2 class="section-title">Диагностика</h2><span class="section-count">' +
        notes.length + ' ' + plural(notes.length, 'замечание', 'замечания', 'замечаний') + '</span></div>' +
        '<div class="notes-grid">' + cards + '</div>';
    }

    // --- детали ---
    const infoRows = [];
    infoRows.push(['Движок', 'New Engine (Ferrite)' + (log.version ? ' · ' + esc(log.version) : '') +
      (log.branch ? ' · ветка ' + esc(log.branch) : '') + (r.buildId ? ' · сборка ' + esc(r.buildId) : '')]);
    infoRows.push(['Лог Ferrite', log.found
      ? esc(baseName(log.logFile) || 'client.log') + (log.pickedGpu ? ' · выбрана GPU ' + esc(log.pickedGpu.name) : '') +
        (log.vramOverBudgetMessages ? ' · выходов за бюджет VRAM: ' + esc(String(log.vramOverBudgetMessages)) : '')
      : 'лога ещё нет — профиль посчитан по системным данным']);
    infoRows.push(['Бэкап', backup
      ? '#' + esc(backup.id) + ' · ' + esc(fmtDate(backup.createdAt)) + ' · профиль «' + esc(backup.tierName) +
        '» · изменений: ' + esc(String(backup.changesCount))
      : 'не создавался — менять было нечего']);
    infoRows.push(['client.cfg', '<span class="mono">' + esc(r.configPath || '—') + '</span>']);
    infoRows.push(['Параметры запуска', (r.launchOptions ? esc(r.launchOptions) : 'не заданы') +
      (stale.length ? ' · движок игнорирует: ' + esc(stale.join(', ')) : '')]);
    const infoHtml = '<div class="card result-info">' + infoRows.map(([k, v]) =>
      '<div class="info-row"><span class="k">' + esc(k) + '</span><span class="v">' + v + '</span></div>').join('') + '</div>';

    const rollbackLink = backup
      ? '<button type="button" class="btn btn-link" data-action="rollback">' + (applied ? 'Откатить изменения' : 'Откатить к бэкапу') + '</button>'
      : '';

    const changesCount = changes.length
      ? changes.length + ' ' + plural(changes.length, 'параметр', 'параметра', 'параметров') +
        ' · без изменений: ' + esc(String(p.kept)) + (backup ? ' · бэкап #' + esc(backup.id) : '')
      : 'проверено ' + esc(String(p.analyzed)) + ' · все соответствуют железу';

    $('resultContent').innerHTML =
      '<div class="result-hero card level-' + lvl + '">' +
        '<div>' +
          '<div class="result-kicker">' + statusChip + engineChip + '<span class="chip dim">' + esc(fmtDate(o.appliedAt)) + '</span></div>' +
          '<h1 class="result-title">' + esc(p.verdict.title) + '</h1>' +
          '<p class="verdict-text">' + esc(p.verdict.text) + '</p>' +
          '<div class="result-meta">' + metaChips + '</div>' +
        '</div>' +
        '<div class="result-side">' +
          '<div class="tier-ring" style="--p:' + tierPct + '">' +
            '<div class="tier-ring-inner"><div class="tier-num">' + (tierNum + 1) + '<small>/5</small></div>' +
            '<div class="tier-cap">уровень</div></div>' +
          '</div>' +
          '<div class="tier-name">' + esc(p.tier.name) + '</div>' +
          '<span class="tier-target">Цель · ' + esc(String(p.tier.targetFps)) + ' FPS' + (p.tier.vramSaver ? ' · VRAM-режим' : '') + '</span>' +
          '<button type="button" class="btn-play" id="btnPlay" data-action="play">' + ICONS.play + '<span>ИГРАТЬ</span></button>' +
          '<div class="play-hint" id="playHint">Rust запустится через Steam с уже готовыми настройками</div>' +
          '<div class="side-links">' + rollbackLink +
            '<button type="button" class="btn btn-link" data-action="help">Как это работает</button>' +
          '</div>' +
        '</div>' +
      '</div>' +

      '<div class="stats-row">' +
        '<div class="stat"><div class="stat-value">' + esc(String(p.analyzed)) + '</div><div class="stat-label">Параметров проверено</div></div>' +
        '<div class="stat"><div class="stat-value ' + (changes.length ? 'amber' : '') + '">' + esc(String(changes.length)) + '</div><div class="stat-label">Изменено</div></div>' +
        '<div class="stat"><div class="stat-value ok">' + esc(String(p.kept)) + '</div><div class="stat-label">Оставлено как было</div></div>' +
        '<div class="stat"><div class="stat-value">' + esc(String(p.tier.targetFps)) + '<span style="font-size:12px;color:var(--muted)"> FPS</span></div><div class="stat-label">Цель по кадрам</div></div>' +
      '</div>' +

      '<div class="section-head"><h2 class="section-title">' + (changes.length ? 'Что изменено в client.cfg' : 'Изменения в client.cfg') + '</h2>' +
        '<span class="section-count">' + changesCount + '</span></div>' +
      changesHtml +
      notesHtml +
      '<div class="section-head"><h2 class="section-title">Детали</h2><span class="section-count">' + esc(p.tier.tagline) + '</span></div>' +
      infoHtml +
      '<div class="result-footer">' +
        '<div style="display:flex;flex-wrap:wrap;gap:8px">' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="open-backups">Папка бэкапов</button>' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="open-game-folder">Папка Rust</button>' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="rescan">Пересканировать</button>' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="check-update">Проверить обновления</button>' +
        '</div>' +
        '<span class="cta-meta" style="text-align:right">Oxidizer v' + esc((state.snap && state.snap.version) || '') + ' · правки только в client.cfg</span>' +
      '</div>';
  }

  // ------------------------------------------------------ заблокированный экран
  function renderBlocked() {
    const snap = state.snap || {};
    const r = snap.rust || {}, hw = snap.hardware || {};
    const gpus = hw.gpus || [];
    const gpu = gpus.find((g) => g.chosen) || gpus[0] || {};
    const b = state.block || autoBlocker(snap) || { code: 'unknown' };
    const code = b.code || 'unknown';
    const stale = r.staleOptions || [];
    const procs = r.runningProcesses || [];

    const TITLES = {
      write_failed: 'Не удалось записать client.cfg',
      backup_failed: 'Не удалось создать бэкап',
      bad_path: 'В этой папке нет Rust',
      launch_failed: 'Не удалось запустить Steam',
      rollback_failed: 'Не удалось откатить конфиг',
      no_backup: 'Нет бэкапа для отката',
      close_failed: 'Не удалось закрыть Rust',
    };

    let icon = 'warn';
    let kicker = 'НУЖНО ВНИМАНИЕ';
    let title = TITLES[code] || 'Что-то пошло не так';
    let text = b.message || '';
    let steps = [];
    let actions = '';
    let extra = '';

    const rescanBtn = '<button type="button" class="btn btn-primary" data-action="rescan">Проверить снова</button>';
    const closeBtns = '<button type="button" class="btn btn-primary" data-action="close-game">Закрыть Rust и продолжить</button>' +
      '<button type="button" class="btn btn-ghost" data-action="check-again">Я закрыл игру — проверить снова</button>';

    if (code === 'not_found') {
      icon = 'search';
      kicker = 'RUST НЕ НАЙДЕНА';
      title = 'Не нашли установленную Rust';
      text = 'Oxidizer искал Rust через реестр Steam, libraryfolders.vdf и типовые папки, но не нашёл игру. Если Rust установлена в нестандартное место — укажи папку вручную.';
      steps = [
        'Убедись, что Rust установлена в Steam: Библиотека → Rust → Установить.',
        'Если игра уже стоит — нажми «Проверить снова».',
        'Если Steam или библиотека в нестандартной папке — впиши путь к Rust в поле ниже.',
      ];
      actions = rescanBtn;
    } else if (code === 'legacy_engine') {
      icon = 'bad';
      kicker = 'СТАРЫЙ ДВИЖОК · UNITY';
      title = 'Найден старый клиент Rust';
      text = 'Oxidizer настраивает только New Engine (Ferrite). В этой папке лежит старый Unity-клиент: его ключи отличаются, и трогать его конфиг было бы вредно.';
      steps = [
        'Открой Steam → Библиотека → ПКМ по Rust → Свойства.',
        'Вкладка «Бета-версии» → выбери ветку new-engine.',
        'Дождись загрузки New Engine и нажми «Проверить снова».',
      ];
      actions = rescanBtn;
    } else if (code === 'unsupported_engine') {
      icon = 'warn';
      kicker = 'ДВИЖОК НЕ ОПРЕДЕЛЁН';
      title = 'Не поняли, какой движок в этой папке';
      text = 'Oxidizer узнаёт New Engine по файлам RustClient.exe и data\\streaming\\default_graphics.cfg. В указанной папке их нет — возможно, установка повреждена или выбрана не та папка.';
      steps = [
        'В Steam: ПКМ по Rust → Свойства → Установленные файлы → Проверить целостность файлов.',
        'Убедись, что выбрана ветка new-engine.',
        'Нажми «Проверить снова» или укажи папку Rust вручную.',
      ];
      actions = rescanBtn;
    } else if (code === 'game_running' || code === 'close_failed') {
      icon = 'lock';
      kicker = code === 'game_running' ? 'ИГРА ЗАПУЩЕНА' : 'RUST НЕ ЗАКРЫЛАСЬ';
      title = code === 'game_running' ? 'Rust сейчас открыта' : 'Не удалось закрыть Rust';
      text = code === 'game_running'
        ? 'Oxidizer меняет client.cfg только при закрытой игре: иначе Rust держит настройки в памяти и перезапишет файл при выходе.'
        : (b.message || 'Rust всё ещё работает. Закрой игру вручную через Steam или диспетчер задач и попробуй снова.');
      const procLine = procs.length ? '<b>Сейчас запущено: ' + esc(procs.join(', ')) + '.</b> ' : '';
      const note = code === 'game_running'
        ? 'Кнопка «Закрыть Rust и продолжить» сначала попросит окно игры закрыться. Если Rust не ответит за 12 секунд, Oxidizer завершит процесс принудительно — несохранённый локальный прогресс может потеряться. Если ты на сервере, надёжнее выйти из игры самому.'
        : 'Можно закрыть игру вручную через Steam или диспетчер задач, затем нажать «Я закрыл игру — проверить снова».';
      extra = '<div class="warn-line"><span>' + procLine + esc(note) + '</span></div>';
      actions = closeBtns;
    } else if (code === 'no_config') {
      icon = 'key';
      kicker = 'НЕТ CLIENT.CFG';
      title = 'Конфиг ещё не создан';
      text = 'New Engine создаёт cfg\\client.cfg при первом запуске или выходе из игры. Запусти Rust один раз (можно дойти до главного меню и выйти), затем вернись и нажми «Проверить снова».';
      extra = '<div class="warn-line"><span>Ожидаемый файл: <code>' + esc(r.configPath || 'cfg\\client.cfg') + '</code></span></div>';
      actions = rescanBtn + '<button type="button" class="btn btn-ghost" data-action="open-game-folder">Открыть папку Rust</button>';
    } else {
      if (!text) text = 'Операция не удалась. Попробуй ещё раз или пересканируй систему.';
      if (code === 'bad_path') {
        steps = ['Проверь путь: нужна папка Rust (например, D:\\steam\\steamapps\\common\\Rust), steamapps\\common или корень библиотеки Steam.'];
      }
      actions = rescanBtn;
    }

    const iconCls = code === 'legacy_engine' ? 'bad'
      : (code === 'game_running' || code === 'close_failed' || code === 'no_config') ? 'info' : '';

    // --- что уже найдено ---
    let detectedHtml = '';
    if (r.found || code === 'game_running' || code === 'close_failed') {
      const rows = [];
      if (r.rustDir) rows.push(['Папка Rust', '<span class="mono">' + esc(r.rustDir) + '</span>']);
      rows.push(['Движок', esc(r.engineLabel || 'не определён')]);
      if (gpu.name) rows.push(['Видеокарта', esc(shortGpu(gpu.name)) + (gpu.vramMb ? ' · ' + esc(fmtGb(gpu.vramMb)) : '')]);
      if (r.configPath) {
        rows.push(['client.cfg', '<span class="mono">' + esc(r.configPath) + '</span>' + (r.configExists ? '' : ' <span class="muted">(файла нет)</span>')]);
      }
      rows.push(['Процессы Rust', procs.length ? esc(procs.join(', ')) : 'не запущены']);
      if (r.launchOptions || stale.length) {
        rows.push(['Параметры запуска', (r.launchOptions ? esc(r.launchOptions) : 'не заданы') +
          (stale.length ? ' · движок игнорирует ' + esc(stale.join(', ')) : '')]);
      }
      detectedHtml = '<div class="card detected-card">' + rows.map(([k, v]) =>
        '<div class="kv"><span class="k">' + esc(k) + '</span><span class="v">' + v + '</span></div>').join('') + '</div>';
    }

    // --- ручной путь ---
    let manualHtml = '';
    const showManual = !(code === 'game_running' || code === 'close_failed' || code === 'no_config');
    if (showManual) {
      const prefill = snap.manualRustPath || r.rustDir || '';
      manualHtml = '<div class="card manual-card">' +
        '<div class="manual-title">Папка Rust вручную</div>' +
        '<form class="manual-row" id="manualForm" autocomplete="off">' +
          '<input class="input" id="manualPath" type="text" spellcheck="false" placeholder="D:\\steam\\steamapps\\common\\Rust" value="' + esc(prefill) + '">' +
          '<button type="submit" class="btn btn-outline" id="btnSetPath">Проверить путь</button>' +
        '</form>' +
        '<div class="manual-hint">Подойдёт папка Rust (…\\common\\Rust), steamapps\\common или корень библиотеки Steam. Путь сохранится для следующих запусков.</div>' +
        '<div class="field-error" id="pathError" hidden></div>' +
      '</div>';
    }

    const stepsHtml = steps.length
      ? '<ol class="blocked-steps">' + steps.map((s) => '<li>' + esc(s) + '</li>').join('') + '</ol>'
      : '';

    const card = '<div class="card blocked-card">' +
      '<div class="blocked-icon ' + iconCls + '">' + (BLOCK_ICONS[icon] || BLOCK_ICONS.warn) + '</div>' +
      '<div class="blocked-kicker">' + esc(kicker) + '</div>' +
      '<h1 class="blocked-title">' + esc(title) + '</h1>' +
      '<p class="blocked-text">' + esc(text) + '</p>' +
      stepsHtml + extra +
      '<div class="blocked-actions">' + actions + '</div>' +
      '<div class="blocked-note">Oxidizer не трогает client.cfg, пока не убедится, что игра закрыта, а движок — New Engine (Ferrite).</div>' +
    '</div>';

    $('blockedContent').innerHTML = '<div class="blocked-wrap">' + card + detectedHtml + manualHtml + '</div>';
  }

  // --------------------------------------------------------- модальные окна
  function openModal(opts) {
    const root = $('modalRoot');
    if (!root) return;
    let html = '<div class="modal-backdrop" data-action="modal-close"></div>' +
      '<div class="modal' + (opts.size === 'sm' ? ' modal-sm' : '') + '" role="dialog" aria-modal="true" aria-label="' + esc(opts.title) + '">' +
      '<div class="modal-head"><div><h2 class="modal-title">' + esc(opts.title) + '</h2>' +
      (opts.sub ? '<p class="modal-sub">' + esc(opts.sub) + '</p>' : '') + '</div>' +
      '<button type="button" class="modal-close" data-action="modal-close" aria-label="Закрыть">✕</button></div>' +
      '<div class="modal-body">' + opts.body + '</div>';
    if (opts.foot) html += '<div class="modal-foot">' + opts.foot + '</div>';
    html += '</div>';
    root.innerHTML = html;
    root.setAttribute('data-modal', opts.key || '');
    root.hidden = false;
  }

  function closeModal() {
    const root = $('modalRoot');
    if (!root || root.hidden) return;
    root.hidden = true;
    root.innerHTML = '';
    root.removeAttribute('data-modal');
  }

  function showToast(text, kind) {
    const t = $('toast');
    if (!t) return;
    clearTimeout(state.toastTimer);
    t.textContent = text;
    t.className = 'toast' + (kind === 'ok' ? ' ok' : kind === 'bad' ? ' bad' : '');
    t.hidden = false;
    state.toastTimer = setTimeout(() => { t.hidden = true; }, kind === 'bad' ? 6500 : 4200);
  }

  // ---------------------------------------------------------------- помощь
  function helpHtml() {
    const ver = (state.snap && state.snap.version) || '';
    return '' +
      '<div class="help-block">' +
        '<h3>Что делает Oxidizer</h3>' +
        '<div class="help-flow">' +
          '<div class="help-flow-item"><b>01 · СКАН</b>Железо из Windows: CPU, ОЗУ, GPU, VRAM, экран и ноутбук это или ПК.</div>' +
          '<div class="help-flow-item"><b>02 · ЛОГ</b>Свежий лог Ferrite: выбранная Vulkan-карта, её VRAM и выходы за бюджет памяти.</div>' +
          '<div class="help-flow-item"><b>03 · КОНФИГ</b>Сверяет client.cfg с таблицей параметров New Engine и снижает только тяжёлое.</div>' +
          '<div class="help-flow-item"><b>04 · ИГРА</b>Бэкап, атомарная запись client.cfg и запуск Rust через Steam.</div>' +
        '</div>' +
        '<p>Никаких пресетов на выбор: уровень профиля (от «Минимального» до «Максимального») и цель по FPS считаются из твоей видеокарты, объёма VRAM, ОЗУ, числа потоков CPU и герцовки экрана.</p>' +
      '</div>' +
      '<div class="help-block">' +
        '<h3>Что Oxidizer не делает</h3>' +
        '<ul class="help-list">' +
          '<li>Не инжектит DLL, не читает и не меняет память игры, не эмулирует ввод и не кликает за тебя.</li>' +
          '<li>Не обходит EAC и не вмешивается в античит: правки в client.cfg делаются только до запуска игры.</li>' +
          '<li>Не правит client.cfg, пока Rust открыта: иначе игра перезапишет файл при выходе.</li>' +
          '<li>Не меняет параметры запуска Steam — только показывает, какие из них New Engine игнорирует (например, <code>-high</code>).</li>' +
        '</ul>' +
      '</div>' +
      '<div class="help-block">' +
        '<h3>Почему это безопасно</h3>' +
        '<p><code>client.cfg</code> — обычный текстовый файл настроек, который игра сама читает при запуске. Oxidizer работает с ним как текстовый редактор: делает копию, меняет значения известных ключей New Engine и записывает файл заново. Перед записью ещё раз проверяется, что Rust не запущена.</p>' +
        '<div class="help-callout">Правила оптимизатора односторонние: он только снижает нагрузку. Если у тебя уже стоят более лёгкие настройки (например, дальность 500 вместо 1000) — они не повышаются, а параметры отклика вроде VSync и лимита FPS приводятся к правильным значениям.</div>' +
      '</div>' +
      '<div class="help-block">' +
        '<h3>Бэкап и откат</h3>' +
        '<p>Перед каждой записью исходный <code>client.cfg</code> сохраняется в <code>%LOCALAPPDATA%\\Oxidizer\\backups\\&lt;id&gt;\\client.cfg</code> вместе с описанием. Кнопка «Откатить» на экране результата возвращает последний бэкап на место. Хранятся 12 последних копий. Откат тоже требует закрытой игры.</p>' +
      '</div>' +
      '<div class="help-block">' +
        '<h3>Обновления</h3>' +
        '<p>Кнопка «Проверить обновления» отправляет один запрос к GitHub Releases API (без данных о твоём ПК) и сравнивает номер последнего релиза с установленной версией. Если вышла новая версия — Oxidizer предложит открыть страницу релиза в браузере. Фоновая проверка и автоустановка не выполняются.</p>' +
      '</div>' +
      '<div class="help-block">' +
        '<h3>Честные ограничения</h3>' +
        '<ul class="help-list">' +
          '<li>Подбор настроек — обоснованная эвристика по GPU, VRAM и логу движка, а не лабораторный бенчмарк. На встроенной графике и картах ниже минимума New Engine стабильный FPS не гарантируется — Oxidizer скажет об этом прямо.</li>' +
          '<li>Ключи <code>client.cfg</code> подобраны под New Engine (Ferrite) и проверены на реальном конфиге игры. Если Rust после обновления изменит смысл или формат ключей, бэкап всегда вернёт исходный файл, а Oxidizer покажет, что именно изменил.</li>' +
          '<li>Драйвер видеокарты и настройки Windows (режим производительности ноутбука, питание) Oxidizer не меняет — только советует в диагностике.</li>' +
        '</ul>' +
      '</div>' +
      '<div class="help-foot"><span>Oxidizer v' + esc(ver) + ' · MIT License · <button type="button" class="link-inline" data-action="open-releases">GitHub</button></span><span>Не связан с Facepunch Studios и Valve</span></div>';
  }

  function openHelp() {
    openModal({
      key: 'help',
      title: 'Как работает Oxidizer',
      sub: 'Автоматическая подстройка client.cfg Rust под New Engine (Ferrite)',
      body: helpHtml(),
      foot: '<button type="button" class="btn btn-ghost" data-action="check-update">Проверить обновления</button>' +
        '<button type="button" class="btn btn-primary" data-action="modal-close">Понятно</button>',
    });
  }

  // ------------------------------------------------------------ обновления
  function checkUpdate() {
    openModal({
      key: 'update',
      size: 'sm',
      title: 'Проверка обновлений',
      sub: 'Смотрим последний релиз на GitHub',
      body: '<div class="update-state"><span class="spinner" aria-hidden="true"></span><span>Соединяемся с GitHub…</span></div>',
      foot: '<button type="button" class="btn btn-ghost" data-action="modal-close">Закрыть</button>',
    });
    send({ cmd: 'check_update' });
  }

  function updatePublishedText(iso) {
    const t = Date.parse(iso || '');
    return Number.isFinite(t) ? fmtDate(Math.floor(t / 1000)) : '';
  }

  function handleUpdateReply(payload) {
    const root = $('modalRoot');
    // Пользователь уже закрыл окно, пока шёл запрос, — не открываем его снова.
    if (!root || root.hidden || root.getAttribute('data-modal') !== 'update') return;
    const u = payload && payload.update;
    const ver = (state.snap && state.snap.version) || '';
    if (payload && payload.ok && u) {
      if (u.hasUpdate) {
        state.updateUrl = u.url || RELEASES_URL;
        const published = updatePublishedText(u.publishedAt);
        openModal({
          key: 'update',
          size: 'sm',
          title: 'Доступно обновление v' + esc(u.latest),
          sub: 'У тебя установлена v' + esc(u.current || ver) + ' · релиз на GitHub',
          body: '<div class="update-box ok"><div class="update-icon">↑</div><div>' +
              '<div class="update-version">Oxidizer v' + esc(u.latest) + '</div>' +
              '<div class="update-text">Новая версия уже опубликована. Скачай свежий архив на GitHub и замени <code>Oxidizer.exe</code> — настройки и бэкапы сохранятся.</div>' +
            '</div></div>' +
            (u.notes ? '<div class="update-notes">' + esc(u.notes) + '</div>' : '') +
            (published ? '<div class="update-meta">Опубликовано: ' + esc(published) + '</div>' : ''),
          foot: '<button type="button" class="btn btn-ghost" data-action="modal-close">Позже</button>' +
            '<button type="button" class="btn btn-primary" data-action="open-update">Скачать на GitHub</button>',
        });
      } else {
        openModal({
          key: 'update',
          size: 'sm',
          title: 'У тебя последняя версия',
          sub: 'Oxidizer v' + esc(u.current || ver) + ' · GitHub',
          body: '<div class="update-box ok"><div class="update-icon">✓</div><div>' +
              '<div class="update-version">Обновлений нет</div>' +
              '<div class="update-text">Установлена самая свежая версия Oxidizer' +
                (u.latest ? ' (последний релиз — v' + esc(u.latest) + ')' : '') + '.</div>' +
            '</div></div>',
          foot: '<button type="button" class="btn btn-ghost" data-action="open-releases">Релизы на GitHub</button>' +
            '<button type="button" class="btn btn-primary" data-action="modal-close">Отлично</button>',
        });
      }
      return;
    }
    const msg = (payload && payload.error && payload.error.message) || 'Не удалось проверить обновления.';
    openModal({
      key: 'update',
      size: 'sm',
      title: 'Не удалось проверить обновления',
      sub: 'Запрос к GitHub Releases API',
      body: '<div class="update-box bad"><div class="update-icon">!</div><div>' +
          '<div class="update-version">GitHub недоступен</div>' +
          '<div class="update-text">' + esc(msg) + '</div>' +
        '</div></div>' +
        '<p class="update-hint">Новую версию всегда можно посмотреть вручную на странице релизов.</p>',
      foot: '<button type="button" class="btn btn-ghost" data-action="modal-close">Закрыть</button>' +
        '<button type="button" class="btn btn-primary" data-action="open-releases">Открыть релизы на GitHub</button>',
    });
  }

  function handleOpenUrlReply(payload) {
    if (payload && !payload.ok) {
      showToast((payload.error && payload.error.message) || 'Не удалось открыть ссылку в браузере.', 'bad');
    }
  }

  function openRollbackConfirm() {
    const b = (state.snap && state.snap.backup) || (state.outcome && state.outcome.backup) || null;
    if (!b) { showToast('Нет бэкапа для отката.', 'bad'); return; }
    openModal({
      size: 'sm',
      title: 'Откатить настройки?',
      sub: 'client.cfg вернётся к состоянию из резервной копии',
      body: '<p class="confirm-text">Oxidizer восстановит <code>client.cfg</code> из бэкапа. Значения, которые сейчас записаны в файл, будут заменены. Если Rust запущена, откат не сработает — сначала закрой игру.</p>' +
        '<div class="confirm-meta">' +
          '<span>Бэкап: <b>#' + esc(b.id) + '</b> · ' + esc(fmtDate(b.createdAt)) + '</span>' +
          '<span>Профиль: ' + esc(b.tierName) + ' · изменений в файле: ' + esc(String(b.changesCount)) + '</span>' +
          '<span>Видеокарта: ' + esc(b.gpu || '—') + '</span>' +
        '</div>',
      foot: '<button type="button" class="btn btn-ghost" data-action="modal-close">Отмена</button>' +
        '<button type="button" class="btn btn-danger" data-action="rollback-confirm">Восстановить бэкап</button>',
    });
  }

  // ------------------------------------------------------------- действия
  function onStart() {
    if (state.work.active) return;
    closeModal();
    startWorking();
    send({ cmd: 'start' });
  }

  function doRescan() {
    if (state.busy) return;
    state.busy = true;
    document.querySelectorAll('[data-action="rescan"],[data-action="check-again"]').forEach((btn) => {
      btn.disabled = true;
      if (btn.getAttribute('data-action') === 'rescan') btn.textContent = 'Проверяем…';
    });
    send({ cmd: 'rescan' });
  }

  function closeGame() {
    if (state.busy) return;
    state.busy = true;
    const btn = document.querySelector('[data-action="close-game"]');
    const again = document.querySelector('[data-action="check-again"]');
    if (btn) { btn.disabled = true; btn.textContent = 'Закрываем Rust…'; }
    if (again) again.disabled = true;
    send({ cmd: 'close_game' });
  }

  function handleCloseGameReply(payload) {
    if (payload && payload.ok) {
      showToast('Rust закрыта. Продолжаем настройку…', 'ok');
      state.busy = true;
      state.autoStart = true;
      send({ cmd: 'rescan' });
    } else {
      state.busy = false;
      state.block = (payload && payload.error) || { code: 'close_failed', message: 'Не удалось закрыть Rust.' };
      renderBlocked();
    }
  }

  function submitPath() {
    if (state.busy) return;
    const input = $('manualPath');
    const err = $('pathError');
    const btn = $('btnSetPath');
    if (!input) return;
    const path = input.value.trim().replace(/^"|"$/g, '');
    if (!path) {
      if (err) { err.textContent = 'Укажи папку с установленной Rust.'; err.hidden = false; }
      input.focus();
      return;
    }
    if (err) err.hidden = true;
    if (btn) { btn.disabled = true; btn.textContent = 'Проверяем…'; }
    input.disabled = true;
    state.busy = true;
    send({ cmd: 'set_path', path: path });
  }

  function handleSetPathReply(payload) {
    state.busy = false;
    if (payload && payload.ok && payload.bootstrap) {
      applyBootstrap(payload.bootstrap);
      if (state.screen === 'blocked') {
        showToast('Путь сохранён, но в этой папке Rust пока не готова к оптимизации.', 'bad');
      } else {
        showToast('Путь сохранён. Oxidizer нашёл Rust.', 'ok');
      }
    } else {
      const btn = $('btnSetPath');
      const input = $('manualPath');
      if (btn) { btn.disabled = false; btn.textContent = 'Проверить путь'; }
      if (input) input.disabled = false;
      const err = $('pathError');
      if (err) {
        err.textContent = (payload && payload.error && payload.error.message) || 'Не удалось проверить путь.';
        err.hidden = false;
      }
    }
  }

  function setPlayHint(text) {
    const el = $('playHint');
    if (el) el.textContent = text;
  }

  function onPlay() {
    const btn = $('btnPlay');
    if (btn) btn.disabled = true;
    setPlayHint('Запускаем Rust через Steam…');
    send({ cmd: 'play' });
  }

  function handlePlayReply(payload) {
    if (payload && payload.ok) {
      setPlayHint('Steam запускает Rust. Можно свернуть Oxidizer и заходить в игру.');
      showToast('Steam запускает Rust — настройки уже записаны в client.cfg.', 'ok');
      setTimeout(() => { const b = $('btnPlay'); if (b) b.disabled = false; }, 3500);
    } else {
      const btn = $('btnPlay');
      if (btn) btn.disabled = false;
      setPlayHint('Rust запустится через Steam с уже готовыми настройками');
      showToast((payload && payload.error && payload.error.message) || 'Не удалось запустить Steam.', 'bad');
    }
  }

  function doRollback() {
    const btn = document.querySelector('[data-action="rollback-confirm"]');
    if (btn) {
      if (btn.disabled) return;
      btn.disabled = true;
      btn.textContent = 'Восстанавливаем…';
    }
    send({ cmd: 'rollback' });
  }

  function handleRollbackReply(payload) {
    if (payload && payload.ok) {
      closeModal();
      state.outcome = null;
      state.block = null;
      applyBootstrap(payload.bootstrap);
      showToast('Готово: client.cfg восстановлен из бэкапа.', 'ok');
    } else {
      const btn = document.querySelector('[data-action="rollback-confirm"]');
      if (btn) { btn.disabled = false; btn.textContent = 'Восстановить бэкап'; }
      showToast((payload && payload.error && payload.error.message) || 'Не удалось откатить конфиг.', 'bad');
    }
  }

  // --------------------------------------------------------- события
  document.addEventListener('click', (e) => {
    const el = e.target.closest('[data-action]');
    if (!el || el.disabled) return;
    const action = el.getAttribute('data-action');
    if (action === 'start') onStart();
    else if (action === 'rescan' || action === 'check-again') doRescan();
    else if (action === 'close-game') closeGame();
    else if (action === 'play') onPlay();
    else if (action === 'rollback') openRollbackConfirm();
    else if (action === 'rollback-confirm') doRollback();
    else if (action === 'open-backups') send({ cmd: 'open_backups' });
    else if (action === 'open-game-folder') send({ cmd: 'open_game_folder' });
    else if (action === 'help') openHelp();
    else if (action === 'modal-close') closeModal();
    else if (action === 'check-update') checkUpdate();
    else if (action === 'open-releases') send({ cmd: 'open_url', url: RELEASES_URL });
    else if (action === 'open-update') send({ cmd: 'open_url', url: state.updateUrl || RELEASES_URL });
  });

  document.addEventListener('submit', (e) => {
    if (e.target && e.target.id === 'manualForm') {
      e.preventDefault();
      submitPath();
    }
  });

  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') closeModal();
  });

  function init() {
    const titlebar = $('titlebar');
    if (titlebar) {
      titlebar.addEventListener('mousedown', (e) => {
        if (e.button !== 0) return;
        if (e.target.closest('button')) return;
        send({ cmd: 'drag' });
      });
    }
    const bind = (id, fn) => { const el = $(id); if (el) el.addEventListener('click', fn); };
    bind('btnMin', () => send({ cmd: 'minimize' }));
    bind('btnMax', () => send({ cmd: 'maximize' }));
    bind('btnClose', () => send({ cmd: 'close' }));
    bind('btnHelp', () => openHelp());
    send({ cmd: 'ready' });
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
