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
    gauge: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4.2 17a8.6 8.6 0 1 1 15.6 0"/><path d="m12 14 3.8-4.2"/><circle cx="12" cy="14.4" r="1.5"/><path d="M5 20h14"/></svg>',
    history: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 12a8 8 0 1 0 2.6-5.9"/><path d="M4 4.5V9h4.5"/><path d="M12 8v4.4l3 1.8"/></svg>',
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
      backups: outcome.backups || base.backups || [],
    });
  }

  function applyBootstrap(snap) {
    state.busy = false;
    const continueAfterClose = state.autoStart;
    state.autoStart = false;
    // Любое пересканирование возвращает на стартовый экран — старый результат больше не актуален.
    state.outcome = null;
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
        state.outcome = null;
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
      case 'set_fps_target': handleSetFpsReply(payload); break;
      case 'backups': handleBackupsReply(payload); break;
      case 'restore_backup': handleRestoreBackupReply(payload); break;
      case 'report': handleReportReply(payload); break;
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
    const backups = s.backups || [];
    const autoFps = Number(s.autoFps) || 60;
    const pickedFps = s.fpsTarget == null ? null : Number(s.fpsTarget);
    const manualFps = pickedFps && pickedFps > 0 && pickedFps < autoFps ? pickedFps : null;
    const effectiveFps = manualFps || autoFps;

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
    if (log.renderWidth && log.renderHeight) {
      rustKv += '<div class="kv"><span class="k">Рендер в логе</span><span class="v">' +
        esc(String(log.renderWidth)) + '×' + esc(String(log.renderHeight)) +
        (log.renderMode ? ' · ' + esc(log.renderMode) : '') + '</span></div>';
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

    // --- Лимит FPS: «Авто» или значение ниже автоматического ---
    const fpsChoices = [30, 60, 75, 90, 100, 120, 144].filter((v) => v < autoFps);
    let fpsBtns = '<button type="button" class="seg-btn' + (manualFps == null ? ' active' : '') + '" data-action="set-fps" data-fps="" aria-pressed="' + (manualFps == null) + '">Авто <span class="seg-num">' + esc(String(autoFps)) + '</span></button>';
    fpsChoices.forEach((v) => {
      fpsBtns += '<button type="button" class="seg-btn' + (manualFps === v ? ' active' : '') + '" data-action="set-fps" data-fps="' + v + '" aria-pressed="' + (manualFps === v) + '">' + v + '</button>';
    });
    const fpsBarHtml = '<div class="fps-bar card">' +
      '<div class="fps-left">' +
        '<span class="fps-icon">' + ICONS.gauge + '</span>' +
        '<div class="fps-copy">' +
          '<div class="fps-title">Лимит FPS <span class="fps-current' + (manualFps ? ' manual' : '') + '">' + esc(String(effectiveFps)) + ' FPS' + (manualFps ? ' · вручную' : ' · авто') + '</span></div>' +
          '<div class="fps-sub">' + (manualFps
            ? 'Выбран вручную: кадры выше ' + esc(String(effectiveFps)) + ' FPS не рисуются — меньше нагрузка и нагрев. Авто для этого железа — ' + esc(String(autoFps)) + ' FPS.'
            : 'Авто: ' + esc(String(autoFps)) + ' FPS — минимум из герцовки экрана и потолка уровня профиля. Можно выбрать ниже: кадры не рисуются выше лимита, нагрузка и нагрев меньше.') +
          '</div>' +
        '</div>' +
      '</div>' +
      '<div class="fps-options" role="group" aria-label="Лимит FPS">' + fpsBtns + '</div>' +
    '</div>';

    $('startContent').innerHTML =
      '<div class="start-hero card">' +
        '<div class="hero-copy">' +
          '<div class="eyebrow"><span class="eyebrow-dot"></span>Автоматический оптимизатор настроек Rust</div>' +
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

      fpsBarHtml +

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
        '<div class="b-actions">' +
          '<button type="button" class="btn btn-outline btn-sm" data-action="open-backup-history">' + ICONS.history + '<span>История бэкапов</span>' +
            (backups.length ? '<span class="btn-count">' + esc(String(backups.length)) + '</span>' : '') + '</button>' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="open-backups">Папка бэкапов</button>' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="open-game-folder">Папка Rust</button>' +
        '</div>' +
      '</div>' +
      '<div class="start-footer">' +
        '<span class="start-footer-note">Oxidizer v' + esc(s.version || '') +
          ' · не связан с Facepunch Studios и Valve · правки только в client.cfg при закрытой игре</span>' +
        '<span class="footer-links">' +
          '<button type="button" class="link-inline" data-action="check-update">Проверить обновления</button>' +
          '<button type="button" class="link-inline" data-action="copy-report">Скопировать отчёт</button>' +
          '<button type="button" class="link-inline" data-action="save-report">Сохранить отчёт</button>' +
        '</span>' +
      '</div>';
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
    const targetFps = Number(p.tier.targetFps) || 0;
    const autoFps = Number(p.tier.autoTargetFps) || targetFps;
    const manualFps = (p.tier.userTargetFps != null && Number(p.tier.userTargetFps) > 0 && Number(p.tier.userTargetFps) < autoFps)
      ? Number(p.tier.userTargetFps) : null;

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
    infoRows.push(['Лимит FPS', esc(String(targetFps)) + ' FPS · ' + (manualFps != null
      ? 'выбрано вручную (авто — ' + esc(String(autoFps)) + ' FPS)'
      : 'авто (герцовка экрана и потолок уровня)')]);
    if (log.renderWidth && log.renderHeight) {
      infoRows.push(['Рендер', esc(String(log.renderWidth)) + '×' + esc(String(log.renderHeight)) +
        (log.renderMode ? ' · ' + esc(log.renderMode) : '')]);
    }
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
          '<span class="tier-target">Цель · ' + esc(String(targetFps)) + ' FPS' + (manualFps != null ? ' · вручную' : '') + (p.tier.vramSaver ? ' · VRAM-режим' : '') + '</span>' +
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
        '<div class="stat"><div class="stat-value">' + esc(String(targetFps)) + '<span class="stat-unit"> FPS</span></div><div class="stat-label">' + (manualFps != null ? 'Лимит вручную' : 'Цель по кадрам') + '</div></div>' +
      '</div>' +

      '<div class="section-head"><h2 class="section-title">' + (changes.length ? 'Что изменено в client.cfg' : 'Изменения в client.cfg') + '</h2>' +
        '<span class="section-count">' + changesCount + '</span></div>' +
      changesHtml +
      notesHtml +
      '<div class="section-head"><h2 class="section-title">Детали</h2><span class="section-count">' + esc(p.tier.tagline) + '</span></div>' +
      infoHtml +
      '<div class="result-footer">' +
        '<div class="footer-actions">' +
          '<button type="button" class="btn btn-outline btn-sm" data-action="copy-report">Скопировать отчёт</button>' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="save-report">Сохранить отчёт</button>' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="open-backup-history">История бэкапов</button>' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="open-backups">Папка бэкапов</button>' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="open-game-folder">Папка Rust</button>' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="rescan">Пересканировать</button>' +
          '<button type="button" class="btn btn-ghost btn-sm" data-action="check-update">Проверить обновления</button>' +
        '</div>' +
        '<span class="cta-meta">Oxidizer v' + esc((state.snap && state.snap.version) || '') + ' · правки только в client.cfg</span>' +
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
          '<div class="help-flow-item"><b>02 · ЛОГ</b>Свежий лог Ferrite: выбранная Vulkan-карта, её VRAM, разрешение рендера и выходы за бюджет памяти.</div>' +
          '<div class="help-flow-item"><b>03 · КОНФИГ</b>Сверяет client.cfg с таблицей параметров New Engine и снижает только тяжёлое.</div>' +
          '<div class="help-flow-item"><b>04 · ИГРА</b>Бэкап, атомарная запись client.cfg и запуск Rust через Steam.</div>' +
        '</div>' +
        '<p>Никаких пресетов на выбор: уровень профиля (от «Минимального» до «Максимального») и цель по FPS считаются из твоей видеокарты, объёма VRAM, ОЗУ, числа потоков CPU, герцовки экрана и разрешения рендера.</p>' +
      '</div>' +
      '<div class="help-block">' +
        '<h3>Лимит FPS и разрешение рендера</h3>' +
        '<ul class="help-list">' +
          '<li><b>Авто.</b> Лимит FPS — меньшее из герцовки основного монитора и потолка уровня профиля (60 / 75 / 100 / 120 / 144 FPS, не ниже 30).</li>' +
          '<li><b>Вручную.</b> На стартовом экране можно выбрать лимит ниже автоматического (30–120 FPS). Итог всегда равен меньшему из двух: поднять лимит выше автоматического или повысить нагрузку нельзя.</li>' +
          '<li><b>Разрешение.</b> Если движок рендерит в 4K (≥ 3840×2160) при VRAM ≤ 6,5 ГБ или в 1440p и выше при VRAM ≤ 4,6 ГБ, уровень профиля ограничивается лёгким. Разрешение берётся из лога Ferrite, иначе — из основного дисплея. Пониженное разрешение уровень не повышает.</li>' +
        '</ul>' +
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
        '<h3>Бэкапы и история</h3>' +
        '<p>Перед каждой записью исходный <code>client.cfg</code> сохраняется в <code>%LOCALAPPDATA%\\Oxidizer\\backups\\&lt;id&gt;\\client.cfg</code> вместе с описанием. Хранятся 12 последних копий. Кнопка «Откатить» на экране результата возвращает активный бэкап, а «История бэкапов» показывает все копии (дата, профиль, GPU, число изменений) и позволяет восстановить любую из них. Восстановление и откат работают только при закрытой игре.</p>' +
      '</div>' +
      '<div class="help-block">' +
        '<h3>Диагностический отчёт для issue</h3>' +
        '<p>Кнопки «Скопировать отчёт» и «Сохранить отчёт» собирают текст для сообщения об ошибке: версия Oxidizer, железо, разбор лога Ferrite, план изменений, заметки и бэкап. Пути к профилю пользователя заменяются на <code>C:\\Users\\&lt;user&gt;</code>. Сохранённые отчёты лежат в <code>%LOCALAPPDATA%\\Oxidizer\\reports</code>. Отчёт никуда не отправляется автоматически.</p>' +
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
        '<button type="button" class="btn btn-ghost" data-action="copy-report">Скопировать отчёт</button>' +
        '<button type="button" class="btn btn-ghost" data-action="save-report">Сохранить отчёт</button>' +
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

  // ------------------------------------------------------- история бэкапов
  function backupRowHtml(b, activeId) {
    const active = b.id === activeId;
    return '<div class="backup-row' + (active ? ' active' : '') + '">' +
      '<div class="backup-row-main">' +
        '<div class="backup-row-top">' +
          '<span class="backup-date">' + esc(fmtDate(b.createdAt)) + '</span>' +
          (active ? '<span class="chip ok">активный</span>' : '') +
          '<span class="backup-id">#' + esc(b.id) + '</span>' +
        '</div>' +
        '<div class="backup-row-meta">' +
          '<span class="backup-pill">' + esc(b.tierName || '—') + '</span>' +
          '<span>' + esc(String(b.changesCount)) + ' ' + plural(b.changesCount, 'изменение', 'изменения', 'изменений') + '</span>' +
          (b.gpu ? '<span class="backup-gpu">' + esc(b.gpu) + '</span>' : '') +
        '</div>' +
      '</div>' +
      '<div class="backup-row-actions">' +
        '<button type="button" class="btn btn-ghost btn-sm" data-action="restore-backup" data-id="' + esc(b.id) + '">Восстановить</button>' +
      '</div>' +
    '</div>';
  }

  function backupsBodyHtml(list, activeId) {
    const backups = list || [];
    if (!backups.length) {
      return '<div class="backups-empty">' +
        '<div class="empty-icon">' + ICONS.shield + '</div>' +
        '<div><div class="empty-title">Бэкапов пока нет</div>' +
        '<div class="empty-text">Перед первой записью Oxidizer сохранит исходный <code>client.cfg</code> — он появится здесь, и его можно будет вернуть в один клик.</div></div>' +
      '</div>';
    }
    return '<p class="backups-lead">Перед каждой записью Oxidizer сохраняет исходный <code>client.cfg</code>. Восстановить можно любой из последних 12 бэкапов — только при закрытой игре. Активный бэкап создан последним СТАРТОМ: именно его возвращает кнопка «Откатить».</p>' +
      '<div class="backup-list">' + backups.map((b) => backupRowHtml(b, activeId)).join('') + '</div>';
  }

  function activeBackupId() {
    const snap = state.snap || {};
    if (snap.backup && snap.backup.id) return snap.backup.id;
    if (state.outcome && state.outcome.backup && state.outcome.backup.id) return state.outcome.backup.id;
    return '';
  }

  function openBackupHistory() {
    const snap = state.snap || {};
    const list = (snap.backups && snap.backups.length ? snap.backups : (state.outcome && state.outcome.backups) || []);
    openModal({
      key: 'backups',
      title: 'История бэкапов',
      sub: list.length
        ? 'Сохранено копий: ' + list.length + ' · хранятся последние 12'
        : 'Резервные копии client.cfg',
      body: backupsBodyHtml(list, activeBackupId()),
      foot: '<button type="button" class="btn btn-ghost" data-action="open-backups">Открыть папку</button>' +
        '<button type="button" class="btn btn-primary" data-action="modal-close">Готово</button>',
    });
    // Подтягиваем свежий список с диска (вдруг бэкапы менялись вне окна).
    send({ cmd: 'list_backups' });
  }

  function handleBackupsReply(payload) {
    if (payload && payload.ok) {
      if (state.snap) state.snap.backups = payload.backups || [];
      const root = $('modalRoot');
      if (!root || root.hidden || root.getAttribute('data-modal') !== 'backups') return;
      const body = root.querySelector('.modal-body');
      if (body) body.innerHTML = backupsBodyHtml(payload.backups || [], activeBackupId());
    }
  }

  function openRestoreConfirm(id) {
    const snap = state.snap || {};
    const pool = (snap.backups || []).concat(state.outcome && state.outcome.backups ? state.outcome.backups : []);
    let b = pool.find((x) => x.id === id) || null;
    if (!b && snap.backup && snap.backup.id === id) b = snap.backup;
    if (!b && state.outcome && state.outcome.backup && state.outcome.backup.id === id) b = state.outcome.backup;
    if (!b) { showToast('Бэкап не найден — открой историю ещё раз.', 'bad'); return; }
    const isActive = b.id === activeBackupId();
    openModal({
      key: 'restore-confirm',
      size: 'sm',
      title: isActive ? 'Откатить настройки?' : 'Восстановить этот бэкап?',
      sub: 'client.cfg вернётся к состоянию из резервной копии',
      body: '<p class="confirm-text">Oxidizer заменит текущий <code>client.cfg</code> содержимым выбранного бэкапа. Значения, которые записаны в файл сейчас, будут заменены. Если Rust запущена, восстановление не сработает — сначала закрой игру.</p>' +
        '<div class="confirm-meta">' +
          '<span>Бэкап: <b>#' + esc(b.id) + '</b> · ' + esc(fmtDate(b.createdAt)) + '</span>' +
          '<span>Профиль: ' + esc(b.tierName || '—') + ' · изменений в файле: ' + esc(String(b.changesCount)) + '</span>' +
          '<span>Видеокарта: ' + esc(b.gpu || '—') + '</span>' +
        '</div>',
      foot: '<button type="button" class="btn btn-ghost" data-action="back-to-backups">Назад к списку</button>' +
        '<button type="button" class="btn btn-danger" data-action="restore-backup-confirm" data-id="' + esc(b.id) + '">Восстановить бэкап</button>',
    });
  }

  function doRestoreBackup(id) {
    const btn = document.querySelector('[data-action="restore-backup-confirm"]');
    if (btn) {
      if (btn.disabled || !id) return;
      btn.disabled = true;
      btn.textContent = 'Восстанавливаем…';
    }
    send({ cmd: 'restore_backup', id: id });
  }

  function handleRestoreBackupReply(payload) {
    if (payload && payload.ok && payload.bootstrap) {
      closeModal();
      state.outcome = null;
      state.block = null;
      state.snap = payload.bootstrap;
      applyBootstrap(payload.bootstrap);
      showToast('Готово: client.cfg восстановлен из бэкапа #' + (payload.restored || '') + '.', 'ok');
    } else {
      const btn = document.querySelector('[data-action="restore-backup-confirm"]');
      if (btn) { btn.disabled = false; btn.textContent = 'Восстановить бэкап'; }
      showToast((payload && payload.error && payload.error.message) || 'Не удалось восстановить бэкап.', 'bad');
    }
  }

  // ------------------------------------------------------------ лимит FPS
  function setFpsTarget(value) {
    const snap = state.snap || {};
    const autoFps = Number(snap.autoFps) || 60;
    const current = snap.fpsTarget == null ? null : Number(snap.fpsTarget);
    const normCurrent = current && current > 0 && current < autoFps ? current : null;
    const next = value === '' || value == null ? null : Number(value);
    if (next === normCurrent) return;
    document.querySelectorAll('[data-action="set-fps"]').forEach((b) => { b.disabled = true; });
    send({ cmd: 'set_fps_target', target: next });
  }

  function handleSetFpsReply(payload) {
    if (payload && payload.ok && payload.bootstrap) {
      const snap = payload.bootstrap;
      state.outcome = null;
      applyBootstrap(snap);
      const autoFps = Number(snap.autoFps) || 0;
      const picked = snap.fpsTarget == null ? null : Number(snap.fpsTarget);
      if (picked && picked > 0 && picked < autoFps) {
        showToast('Лимит FPS: ' + picked + ' — применится при следующем СТАРТЕ.', 'ok');
      } else {
        showToast('Лимит FPS: авто (' + autoFps + ' FPS).', 'ok');
      }
    } else {
      document.querySelectorAll('[data-action="set-fps"]').forEach((b) => { b.disabled = false; });
      showToast((payload && payload.error && payload.error.message) || 'Не удалось сохранить лимит FPS.', 'bad');
    }
  }

  // --------------------------------------------------- диагностический отчёт
  function reportContext() {
    const o = state.outcome;
    const snap = state.snap || {};
    if (o && o.plan) return { plan: o.plan, backup: o.backup || null };
    return { plan: null, backup: snap.backup || null };
  }

  function copyReport() {
    send({ cmd: 'copy_report', context: reportContext() });
  }

  function saveReport() {
    send({ cmd: 'save_report', context: reportContext() });
  }

  function handleReportReply(payload) {
    if (payload && payload.ok) {
      if (payload.action === 'copy') {
        showToast('Отчёт скопирован в буфер обмена — вставь его в issue на GitHub. Имя пользователя в путях скрыто.', 'ok');
      } else {
        openModal({
          key: 'report-saved',
          size: 'sm',
          title: 'Отчёт сохранён',
          sub: 'Файл для прикрепления к issue на GitHub',
          body: '<div class="report-saved">' +
              '<div class="report-saved-icon">' + ICONS.shield + '</div>' +
              '<div class="report-saved-text">В отчёте: версия Oxidizer, железо, разбор лога Ferrite, план изменений, заметки и бэкап. Пути к профилю пользователя заменены на <code>C:\\Users\\&lt;user&gt;</code>.</div>' +
            '</div>' +
            '<div class="report-path"><span class="k">Файл</span><code>' + esc(payload.path || '') + '</code></div>',
          foot: '<button type="button" class="btn btn-ghost" data-action="copy-report">Скопировать текст</button>' +
            '<button type="button" class="btn btn-ghost" data-action="open-reports">Открыть папку</button>' +
            '<button type="button" class="btn btn-primary" data-action="modal-close">Готово</button>',
        });
      }
      return;
    }
    showToast((payload && payload.error && payload.error.message) || 'Не удалось сформировать отчёт.', 'bad');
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
    else if (action === 'set-fps') setFpsTarget(el.getAttribute('data-fps') || '');
    else if (action === 'open-backup-history' || action === 'back-to-backups') openBackupHistory();
    else if (action === 'restore-backup') openRestoreConfirm(el.getAttribute('data-id') || '');
    else if (action === 'restore-backup-confirm') doRestoreBackup(el.getAttribute('data-id') || '');
    else if (action === 'copy-report') copyReport();
    else if (action === 'save-report') saveReport();
    else if (action === 'open-reports') send({ cmd: 'open_reports' });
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
