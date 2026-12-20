<script lang="ts">
  import { onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { invoke, isTauri } from '@tauri-apps/api/core';
  import { fade } from 'svelte/transition';

  type Page = 'Главная' | 'Сборки' | 'Каталог' | 'Скины' | 'Миры' | 'Сеть' | 'Серверы' | 'Настройки';
  type Settings = { ramMb: number; javaPath: string; closeOnLaunch: boolean; proxyMode: 'system' | 'none' | 'custom'; proxyUrl: string; sound: boolean; animations: boolean; language: 'ru' | 'en' };
  type Probe = { id: string; label: string; url: string; status: 'online' | 'offline' | 'timeout' | 'error'; statusCode?: number; elapsedMs: number; checkedAt: number; detail: string; cached: boolean };
  const pages: Page[] = ['Главная', 'Сборки', 'Каталог', 'Скины', 'Миры', 'Сеть', 'Серверы', 'Настройки'];
  const glyphs: Record<Page, string> = { 'Главная': '⌂', 'Сборки': '▦', 'Каталог': '▤', 'Скины': '♟', 'Миры': '▧', 'Сеть': '⌁', 'Серверы': '◈', 'Настройки': '⚙' };
  const defaults: Settings = { ramMb: 4096, javaPath: '', closeOnLaunch: false, proxyMode: 'system', proxyUrl: '', sound: true, animations: true, language: 'ru' };
  const demoPosts = [
    { title: 'Добро пожаловать!', body: 'Здесь будут новости и обновления KBOKlaunch.', note: 'Подключи адрес репозитория контента в настройках.' },
    { title: 'Сборки и версии', body: 'Создавай отдельные профили для модов, версий и миров.', note: 'Список появится после подключения ядра запуска.' },
    { title: 'Панорамы Minecraft', body: 'Главная сцена будет меняться вместе с версией игры.', note: 'Пока здесь макет, а не 3D-сцена.' },
  ];
  let page = $state<Page>('Главная');
  let feedChannel = $state(0);
  let saved = $state(false);
  let settingsMessage = $state('Изменения применяются после сохранения');
  let settingsError = $state(false);
  let native = $state(false);
  let checking = $state(false);
  let probes = $state<Probe[]>([]);
  let networkMessage = $state('Нажми «Проверить сеть», чтобы проверить доступность сервисов.');
  let settings = $state<Settings>({ ...defaults });
  let audioContext: AudioContext | undefined;

  function playUiSound(event: MouseEvent) {
    if (!settings.sound || !(event.target as HTMLElement).closest('button')) return;
    try {
      audioContext ??= new AudioContext();
      if (audioContext.state === 'suspended') void audioContext.resume();
      const oscillator = audioContext.createOscillator();
      const gain = audioContext.createGain();
      oscillator.type = 'square';
      oscillator.frequency.value = 720;
      gain.gain.setValueAtTime(0.018, audioContext.currentTime);
      gain.gain.exponentialRampToValueAtTime(0.001, audioContext.currentTime + 0.035);
      oscillator.connect(gain);
      gain.connect(audioContext.destination);
      oscillator.start();
      oscillator.stop(audioContext.currentTime + 0.035);
    } catch { /* Web Audio may be unavailable; the interface remains usable. */ }
  }

  onMount(async () => {
    native = await isTauri();
    if (native) {
      try { settings = { ...defaults, ...await invoke<Settings>('get_settings') }; }
      catch (error) { settingsError = true; settingsMessage = `Не удалось загрузить настройки: ${String(error)}`; }
    } else {
      try {
        const stored = localStorage.getItem('kboklaunch-settings');
        if (stored) settings = { ...defaults, ...JSON.parse(stored) };
      } catch (error) { settingsError = true; settingsMessage = `Не удалось загрузить настройки: ${String(error)}`; }
    }
  });

  async function saveSettings() {
    saved = false;
    settingsError = false;
    settingsMessage = 'Изменения применяются после сохранения';
    if (settings.proxyMode === 'custom' && !/^(https?|socks5):\/\//i.test(settings.proxyUrl.trim())) {
      settingsError = true;
      settingsMessage = 'Укажи адрес вида http://, https:// или socks5://';
      return;
    }
    if (native) {
      try { await invoke('save_settings', { settings }); }
      catch (error) { settingsError = true; settingsMessage = `Не удалось сохранить настройки: ${String(error)}`; return; }
    } else {
      try { localStorage.setItem('kboklaunch-settings', JSON.stringify(settings)); }
      catch (error) { settingsError = true; settingsMessage = `Не удалось сохранить настройки: ${String(error)}`; return; }
    }
    saved = true;
    settingsMessage = 'Настройки сохранены';
    window.setTimeout(() => { saved = false; settingsMessage = 'Изменения применяются после сохранения'; }, 2400);
  }

  async function runNetworkCheck(force = false) {
    if (!native) { networkMessage = 'Проверка сервисов запускается в приложении KBOKlaunch, не в браузерном макете.'; return; }
    checking = true;
    networkMessage = 'Проверяю адреса через выбранный режим прокси…';
    try {
      const result = await invoke<{ probes: Probe[]; cached: boolean }>('check_network', { force });
      probes = result.probes;
      const online = probes.filter((probe) => probe.status === 'online').length;
      networkMessage = result.cached ? `Показан сохранённый результат проверки · доступно ${online} из ${probes.length}` : `Проверка завершена · доступно ${online} из ${probes.length}`;
    } catch (error) { networkMessage = `Не удалось выполнить проверку: ${String(error)}`; }
    finally { checking = false; }
  }

  async function startWindowDrag(event: MouseEvent) {
    if (!native || event.button !== 0) return;
    if ((event.target as HTMLElement).closest('button')) return;
    await getCurrentWindow().startDragging();
  }

  async function startKeyboardWindowDrag(event: KeyboardEvent) {
    if (!native || !['Enter', ' '].includes(event.key)) return;
    event.preventDefault();
    await getCurrentWindow().startDragging();
  }

  async function windowAction(action: 'minimize' | 'maximize' | 'close') {
    if (!native) return;
    const win = getCurrentWindow();
    if (action === 'minimize') await win.minimize();
    else if (action === 'maximize') await win.toggleMaximize();
    else await win.close();
  }
</script>

<svelte:head><title>KBOKlaunch — полная версия</title><meta name="description" content="Лаунчер Minecraft KBOKlaunch" /></svelte:head>

<svelte:window onmousedown={playUiSound} />
<div class="window-shell">
  <header class="titlebar" data-tauri-drag-region onmousedown={startWindowDrag} onkeydown={startKeyboardWindowDrag} role="toolbar" aria-label="Панель окна KBOKlaunch" tabindex="0">
    <div class="brand-mini" data-tauri-drag-region><span class="brand-dot">▪</span> KBOKlaunch <span class="edition">ПОЛНАЯ ВЕРСИЯ</span></div>
    <div class="window-controls"><button aria-label="Свернуть" onclick={() => windowAction('minimize')}>−</button><button aria-label="Развернуть" onclick={() => windowAction('maximize')}>□</button><button aria-label="Закрыть" class="close" onclick={() => windowAction('close')}>×</button></div>
  </header>
    <div class="app-layout">
    <aside class="sidebar"><nav aria-label="Основная навигация">{#each pages as item}<button class={{ 'nav-item': true, active: page === item }} aria-current={page === item ? 'page' : undefined} onclick={() => page = item}><span class="nav-icon">{glyphs[item]}</span><span>{item}</span></button>{/each}</nav><div class="account"><div class="avatar">P</div><span>Player</span><small>Офлайн</small></div></aside>
    <main class="main-content">
      {#key page}
      <div class="page-view" in:fade={{ duration: settings.animations ? 160 : 0 }} out:fade={{ duration: settings.animations ? 80 : 0 }}>
      {#if page === 'Главная'}
        <section class="welcome panel"><div><div class="wordmark"><span>KBOK</span>LAUNCH</div><p>Лаунчер Minecraft · полная версия</p></div><div class="welcome-meta"><div class="meta-chip"><i></i> Player · офлайн-режим</div><div class="meta-chip">Сборка пока не выбрана</div><div class="meta-chip wide">Выбери профиль, чтобы перейти к настройке игры.</div></div></section>
        <section class="home-grid"><div class="feed panel"><div class="feed-tabs"><button class={{ tab: true, chosen: feedChannel === 0 }} onclick={() => feedChannel = 0}>@KBAKEH</button><button class={{ tab: true, chosen: feedChannel === 1 }} onclick={() => feedChannel = 1}>@KBAKEHreal</button></div>{#each demoPosts as post}<article class="feed-card"><b>{post.title}</b><p>{post.body}</p><small>{post.note}</small></article>{/each}<div class="feed-foot">Канал {feedChannel === 0 ? '@KBAKEH' : '@KBAKEHreal'} · лента подключается отдельно</div></div>
          <div class="scene panel" aria-label="Декоративный макет деревенской сцены"><div class="scene-sky"></div><div class="scene-sun"></div><div class="cloud cloud-one"></div><div class="cloud cloud-two"></div><div class="hills hill-back"></div><div class="hills hill-front"></div><div class="tree tree-one"><i></i><b></b></div><div class="tree tree-two"><i></i><b></b></div><div class="tree tree-three"><i></i><b></b></div><div class="house"><i></i><b></b></div><div class="player"><i class="head"></i><i class="body"></i><i class="leg left"></i><i class="leg right"></i></div><div class="scene-tag">ПРЕДПРОСМОТР СЦЕНЫ</div><div class="scene-status">Иллюстрация-заглушка · не игровой 3D-мир</div><div class="ground"></div></div>
        </section>
        <section class="playbar panel"><button class="button gray build-select" onclick={() => page = 'Сборки'}>Сборка ещё не выбрана</button><button class="button green play-button" onclick={() => page = 'Сборки'}>СБОРКИ</button><button class="button gray utility" onclick={() => page = 'Настройки'}>Настройки</button></section>
      {:else if page === 'Настройки'}
        <section class="page-heading"><div><span class="eyebrow">ПАРАМЕТРЫ ПРИЛОЖЕНИЯ</span><h1>Настройки</h1><p>Параметры запуска и подключения KBOKlaunch.</p></div></section>
        <section class="settings-grid">
          <article class="settings-card panel"><h2>Игра</h2><label class="setting-row"><span><b>Оперативная память</b><small>Выделено игре: {Math.round(settings.ramMb / 1024 * 10) / 10} ГБ</small></span><input aria-label="Оперативная память" type="range" min="1024" max="16384" step="512" bind:value={settings.ramMb} /></label><label class="setting-row vertical"><span><b>Путь к Java</b><small>Пустое поле — автоматический поиск.</small></span><input class="text-input" placeholder="Автоматический поиск" bind:value={settings.javaPath} /></label><label class="setting-row"><span><b>Закрывать после запуска</b><small>Игра продолжит работать отдельно.</small></span><input class="toggle" type="checkbox" bind:checked={settings.closeOnLaunch} /></label></article>
          <article class="settings-card panel"><h2>Подключение</h2><label class="setting-row vertical"><span><b>Прокси для запросов лаунчера</b><small>Используются стандартные HTTP_PROXY, HTTPS_PROXY и ALL_PROXY; системные настройки Windows отдельно не читаются.</small></span><select class="text-input" bind:value={settings.proxyMode}><option value="system">Переменные среды прокси</option><option value="none">Без прокси</option><option value="custom">Свой HTTP(S) или SOCKS5</option></select></label>{#if settings.proxyMode === 'custom'}<label class="setting-row vertical"><span><b>Адрес прокси</b><small>Например: http://127.0.0.1:8080 или socks5://127.0.0.1:1080. Учётные данные в URL не поддерживаются.</small></span><input class="text-input" placeholder="http://, https:// или socks5://" bind:value={settings.proxyUrl} autocomplete="off" /></label>{/if}<div class="notice"><span>i</span><p>Сохранение прокси изменит конфигурацию клиента при следующем сетевом запросе. Пароль в сообщениях интерфейса не показывается.</p></div></article>
          <article class="settings-card panel"><h2>Внешний вид</h2><label class="setting-row"><span><b>Звуки интерфейса</b><small>Короткий звук нажатия.</small></span><input class="toggle" type="checkbox" bind:checked={settings.sound} /></label><label class="setting-row"><span><b>Анимации</b><small>Отключай для экономии ресурсов.</small></span><input class="toggle" type="checkbox" bind:checked={settings.animations} /></label><label class="setting-row"><span><b>Язык интерфейса</b><small>Язык приложения.</small></span><select class="text-input compact" bind:value={settings.language}><option value="ru">Русский</option><option value="en" disabled>English · скоро</option></select></label></article>
          <article class="settings-card panel"><h2>Хранение</h2><div class="setting-row"><span><b>Настройки и кэш проверки</b><small>Служебные данные хранятся в каталоге приложения.</small></span><span class="status-mark">ЛОКАЛЬНО</span></div><div class="notice"><span>i</span><p>Вводи только адрес своего прокси. Не вставляй секреты и пароли в публичные логи.</p></div></article>
        </section><div class="save-row"><span class={{ 'save-message': true, saved, error: settingsError }}>{settingsMessage}</span><button class="button green save-button" onclick={saveSettings}>СОХРАНИТЬ</button></div>
      {:else if page === 'Сеть'}
        <section class="page-heading network-heading"><div><span class="eyebrow">ДИАГНОСТИКА ПОДКЛЮЧЕНИЯ</span><h1>Сеть</h1><p>Проверка доступности сервисов через выбранный прокси.</p></div><button class="button green check-button" disabled={checking} onclick={() => runNetworkCheck(true)}>{checking ? 'ПРОВЕРЯЮ…' : 'ПРОВЕРИТЬ СЕТЬ'}</button></section>
        <div class="network-summary panel"><span class={{ 'network-message': true, checking }}>{networkMessage}</span><button class="button gray refresh-button" disabled={checking} onclick={() => runNetworkCheck(false)}>Обновить</button></div>
        <section class="probe-list" aria-live="polite" role="status">{#if probes.length === 0}<div class="empty-probes panel"><div class="empty-symbol">⌁</div><h2>Проверка ещё не запускалась</h2><p>Будут проверены публичные адреса Minecraft, Modrinth, Fabric и GitHub. Пароли и содержимое прокси не выводятся.</p><button class="button gray" disabled={checking} onclick={() => runNetworkCheck(true)}>НАЧАТЬ ПРОВЕРКУ</button></div>{:else}{#each probes as probe}<article class="probe-row panel"><div class="probe-name"><b>{probe.label}</b><small>{probe.url}</small></div><span class={{ 'probe-state': true, online: probe.status === 'online', offline: probe.status === 'offline' || probe.status === 'timeout' }}>{probe.status === 'online' ? 'ДОСТУПЕН' : probe.status === 'timeout' ? 'ТАЙМАУТ' : probe.status === 'offline' ? 'НЕТ СОЕДИНЕНИЯ' : 'ОШИБКА'}</span><span class="probe-time">{probe.elapsedMs} мс</span><small class="probe-detail">{probe.detail}{probe.statusCode ? ` · HTTP ${probe.statusCode}` : ''}</small></article>{/each}{/if}</section>
        <div class="network-note">Результаты проверки кэшируются на 60 секунд; кнопка «Проверить сеть» запускает новую проверку. Резервный CDN для GitHub проверяется отдельно.</div>
      {:else}
        <section class="page-heading"><div><span class="eyebrow">РАЗДЕЛ ЛАУНЧЕРА</span><h1>{page}</h1><p>Выбери действие или вернись на главную.</p></div></section><section class="coming panel"><div class="coming-icon">{glyphs[page]}</div><h2>Раздел ещё не подключён</h2><p>Навигация работает. Функции этого раздела появятся вместе с этапами сборок, каталога, скинов и миров.</p>{#if page === 'Сборки'}<button class="button green" onclick={() => page = 'Настройки'}>ОТКРЫТЬ НАСТРОЙКИ</button>{:else}<button class="button gray" onclick={() => page = 'Главная'}>НА ГЛАВНУЮ</button>{/if}</section>
      {/if}
      </div>
      {/key}
    </main>
  </div>
</div>
