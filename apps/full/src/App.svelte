<script lang="ts">
  import { onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { invoke, isTauri } from '@tauri-apps/api/core';

  type Page = 'Главная' | 'Сборки' | 'Каталог' | 'Скины' | 'Миры' | 'Сеть' | 'Серверы' | 'Настройки';
  type Settings = { ramMb: number; javaPath: string; closeOnLaunch: boolean; proxyMode: string; proxyUrl: string; sound: boolean; animations: boolean; language: string };
  const pages: Page[] = ['Главная', 'Сборки', 'Каталог', 'Скины', 'Миры', 'Сеть', 'Серверы', 'Настройки'];
  const glyphs: Record<Page, string> = { 'Главная': '⌂', 'Сборки': '▦', 'Каталог': '▤', 'Скины': '♟', 'Миры': '▧', 'Сеть': '⌁', 'Серверы': '◈', 'Настройки': '⚙' };
  let page: Page = 'Главная';
  let saved = false;
  let settingsMessage = 'Изменения применяются после сохранения';
  let settingsError = false;
  let native = false;
  let settings: Settings = { ramMb: 4096, javaPath: '', closeOnLaunch: false, proxyMode: 'system', proxyUrl: '', sound: true, animations: true, language: 'ru' };

  onMount(async () => {
    native = await isTauri();
    if (native) {
      try { settings = await invoke<Settings>('get_settings'); } catch (error) { settingsError = true; settingsMessage = `Не удалось загрузить настройки: ${String(error)}`; }
    } else {
      try {
        const stored = localStorage.getItem('kboklaunch-settings');
        if (stored) settings = { ...settings, ...JSON.parse(stored) };
      } catch (error) { settingsError = true; settingsMessage = `Не удалось загрузить настройки: ${String(error)}`; }
    }
  });

  async function saveSettings() {
    saved = false;
    settingsError = false;
    settingsMessage = 'Изменения применяются после сохранения';
    if (settings.proxyMode === 'custom' && settings.proxyUrl.trim() && !/^(https?|socks5):\/\//i.test(settings.proxyUrl.trim())) {
      settingsError = true;
      settingsMessage = 'Адрес прокси должен начинаться с http://, https:// или socks5://';
      return;
    }
    if (native) {
      try { await invoke('save_settings', { settings }); }
      catch (error) {
        settingsError = true;
        settingsMessage = `Не удалось сохранить настройки: ${String(error)}`;
        return;
      }
    } else {
      try { localStorage.setItem('kboklaunch-settings', JSON.stringify(settings)); }
      catch (error) {
        settingsError = true;
        settingsMessage = `Не удалось сохранить настройки: ${String(error)}`;
        return;
      }
    }
    saved = true;
    settingsMessage = 'Настройки сохранены';
    window.setTimeout(() => { saved = false; settingsMessage = 'Изменения применяются после сохранения'; }, 2200);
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

<div class="window-shell">
  <header class="titlebar" data-tauri-drag-region>
    <div class="brand-mini" data-tauri-drag-region><span class="brand-dot">▪</span> KBOKlaunch <span class="edition">ПОЛНАЯ ВЕРСИЯ</span></div>
    <div class="window-controls">
      <button aria-label="Свернуть" onclick={() => windowAction('minimize')}>−</button>
      <button aria-label="Развернуть" onclick={() => windowAction('maximize')}>□</button>
      <button aria-label="Закрыть" class="close" onclick={() => windowAction('close')}>×</button>
    </div>
  </header>
  <div class="app-layout">
    <aside class="sidebar">
      <nav aria-label="Основная навигация">
        {#each pages as item}
          <button class:active={page === item} class="nav-item" onclick={() => page = item}>
            <span class="nav-icon">{glyphs[item]}</span><span>{item}</span>
          </button>
        {/each}
      </nav>
      <div class="account"><div class="avatar">S</div><span>Player</span><small>Офлайн</small></div>
    </aside>

    <main class="main-content">
      {#if page === 'Главная'}
        <section class="welcome panel">
          <div><div class="wordmark"><span>KBOK</span>LAUNCH</div><p>полная версия · сборки, моды, питомцы</p></div>
          <div class="welcome-meta"><div class="meta-chip"><i></i> Player · Офлайн</div><div class="meta-chip">Выживание · 1.21.4 Vanilla</div><div class="meta-chip wide">Выберите сборку и настройте лаунчер под себя</div></div>
        </section>
        <section class="home-grid">
          <div class="feed panel">
            <div class="feed-tabs"><button class="tab selected">@KBAKEH</button><button class="tab">@KBAKEHreal</button></div>
            <article class="feed-card"><b>Добро пожаловать!</b><p>Полная версия KBOKlaunch готовится к запуску.</p><small>Новости появятся после подключения контента.</small></article>
            <article class="feed-card"><b>Твоя следующая сборка</b><p>Создай отдельный профиль для модов и миров.</p><small>Сборки · версии · загрузчики</small></article>
            <article class="feed-card"><b>Панорамы Minecraft</b><p>Главная сцена будет настраиваться под версию игры.</p><small>Контент обновляется отдельно</small></article>
            <div class="feed-foot">Лента контента пока не подключена</div>
          </div>
          <div class="scene panel" aria-label="Предпросмотр сцены деревни">
            <div class="scene-sky"></div><div class="scene-sun"></div><div class="cloud cloud-one"></div><div class="cloud cloud-two"></div>
            <div class="hills hill-back"></div><div class="hills hill-front"></div>
            <div class="tree tree-one"><i></i><b></b></div><div class="tree tree-two"><i></i><b></b></div><div class="tree tree-three"><i></i><b></b></div>
            <div class="house"><i></i><b></b></div>
            <div class="player"><i class="head"></i><i class="body"></i><i class="leg left"></i><i class="leg right"></i></div>
            <div class="scene-tag">1.21.4 · Деревня · предпросмотр</div><div class="scene-status">3D-панорама будет подключена в этапе 10</div>
            <div class="ground"></div>
          </div>
        </section>
        <section class="playbar panel">
          <button class="button gray build-select" onclick={() => page = 'Сборки'}>Выживание · 1.21.4 · Vanilla</button>
          <button class="button green play-button" onclick={() => page = 'Сборки'}>СБОРКИ</button>
          <button class="button gray utility" onclick={() => page = 'Настройки'}>Настройки</button>
        </section>
      {:else if page === 'Настройки'}
        <section class="page-heading"><div><span class="eyebrow">KBOKLAUNCH / ПАРАМЕТРЫ</span><h1>Настройки</h1><p>Основные параметры лаунчера и запуска игры.</p></div></section>
        <section class="settings-grid">
          <article class="settings-card panel"><h2>Игра</h2>
            <label class="setting-row"><span><b>Оперативная память</b><small>Выделено игре: {settings.ramMb} МБ</small></span><input aria-label="Оперативная память" type="range" min="1024" max="16384" step="512" bind:value={settings.ramMb} /></label>
            <label class="setting-row vertical"><span><b>Путь к Java</b><small>Оставьте пустым для автоматического поиска.</small></span><input class="text-input" placeholder="Автоматический поиск" bind:value={settings.javaPath} /></label>
            <label class="setting-row"><span><b>Закрывать лаунчер после запуска</b><small>Игра продолжит работать отдельно.</small></span><input class="toggle" type="checkbox" bind:checked={settings.closeOnLaunch} /></label>
          </article>
          <article class="settings-card panel"><h2>Подключение</h2>
            <label class="setting-row vertical"><span><b>Прокси</b><small>Системный прокси или собственный адрес.</small></span><select class="text-input" bind:value={settings.proxyMode}><option value="system">Системный</option><option value="none">Отключён</option><option value="custom">HTTP / SOCKS5</option></select></label>
            {#if settings.proxyMode === 'custom'}<label class="setting-row vertical"><span><b>Адрес прокси</b><small>Например: socks5://127.0.0.1:1080</small></span><input class="text-input" placeholder="http:// или socks5://" bind:value={settings.proxyUrl} /></label>{/if}
            <div class="notice"><span>i</span><p>Сетевые резервные адреса и диагностика подключаются в рамках этапа 1.</p></div>
          </article>
          <article class="settings-card panel"><h2>Внешний вид</h2>
            <label class="setting-row"><span><b>Звуки интерфейса</b><small>Короткий звук нажатия.</small></span><input class="toggle" type="checkbox" bind:checked={settings.sound} /></label>
            <label class="setting-row"><span><b>Анимации</b><small>Отключайте для экономии ресурсов.</small></span><input class="toggle" type="checkbox" bind:checked={settings.animations} /></label>
            <label class="setting-row"><span><b>Язык интерфейса</b><small>Другие языки появятся позже.</small></span><select class="text-input compact" bind:value={settings.language}><option value="ru">Русский</option><option value="en">English</option></select></label>
          </article>
        </section>
      <div class="save-row"><span class:saved class:error={settingsError}>{settingsMessage}</span><button class="button green save-button" onclick={saveSettings}>СОХРАНИТЬ</button></div>
      {:else}
        <section class="page-heading"><div><span class="eyebrow">KBOKLAUNCH / {page.toUpperCase()}</span><h1>{page}</h1><p>Этот раздел предусмотрен планом полной версии.</p></div></section>
        <section class="coming panel"><div class="coming-icon">{glyphs[page]}</div><h2>Раздел готовится</h2><p>Сейчас мы закладываем основу оболочки. Функции этого раздела появятся на следующих этапах.</p><button class="button gray" onclick={() => page = 'Главная'}>НА ГЛАВНУЮ</button></section>
      {/if}
    </main>
  </div>
</div>
