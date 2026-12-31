<script lang="ts">
  import './app.css';
  import Icon from './lib/Icon.svelte';
  import { app, type Route } from './lib/stores.svelte';
  import { auth } from './lib/auth.svelte';
  import { backups } from './lib/backups.svelte';
  import { updates } from './lib/updates.svelte';
  import Home from './lib/screens/Home.svelte';
  import Train from './lib/screens/Train.svelte';
  import Summary from './lib/screens/Summary.svelte';
  import Courses from './lib/screens/Courses.svelte';
  import Lab from './lib/screens/Lab.svelte';
  import Stats from './lib/screens/Stats.svelte';
  import Settings from './lib/screens/Settings.svelte';

  app.load();
  auth.init();
  void app.loadLibrary();

  // Let the initial cloud merge settle, then back up locally and look for updates.
  setTimeout(() => {
    void backups.auto();
    void updates.auto();
  }, 6000);

  const nav: {
    route: Route;
    label: string;
    icon: 'home' | 'play' | 'book' | 'chart' | 'target' | 'gear';
  }[] = [
    { route: 'home', label: 'Home', icon: 'home' },
    { route: 'train', label: 'Train', icon: 'play' },
    { route: 'courses', label: 'Courses', icon: 'book' },
    { route: 'lab', label: 'Lab', icon: 'target' },
    { route: 'stats', label: 'Stats', icon: 'chart' },
    { route: 'settings', label: 'Settings', icon: 'gear' },
  ];

  function go(route: Route): void {
    if (route === 'train' && !app.session) {
      app.notify('Start a session first');
      return;
    }
    app.route = route;
  }
</script>

<div class="shell">
  <aside class="sidebar">
    <div class="brand">
      <span class="mark">♞</span>
      <span>
        <strong>Woodpecker</strong>
        <small>trainer</small>
      </span>
    </div>

    <nav aria-label="Main">
      {#each nav as item}
        <button
          class="nav-item"
          class:active={app.route === item.route}
          onclick={() => go(item.route)}
        >
          <Icon name={item.icon} />
          {item.label}
        </button>
      {/each}
    </nav>

    <div class="side-foot">
      {#if auth.configured && auth.available}
        <button
          class="account"
          onclick={() => go('settings')}
          title={auth.signedIn ? `Signed in as ${auth.email}` : 'Sign in with Google'}
        >
          {#if auth.signedIn && auth.avatar}
            <img class="avatar" src={auth.avatar} alt="" referrerpolicy="no-referrer" />
          {:else if auth.signedIn}
            <span class="avatar fallback">{auth.initials}</span>
          {:else}
            <span class="avatar fallback">G</span>
          {/if}
          <span class="who">
            <strong>{auth.signedIn ? auth.name : 'Sign in'}</strong>
            <small>{auth.signedIn ? (auth.syncing ? 'Syncing…' : 'Google account') : 'with Google'}</small>
          </span>
        </button>
      {/if}
      <div class="tags">
        <span class="tag">v0.6.1</span>
        <span class="tag">GPL-3.0</span>
      </div>
    </div>
  </aside>

  <main class="main">
    {#if app.route === 'home'}
      <Home />
    {:else if app.route === 'train'}
      <Train />
    {:else if app.route === 'summary'}
      <Summary />
    {:else if app.route === 'courses'}
      <Courses />
    {:else if app.route === 'lab'}
      <Lab />
    {:else if app.route === 'stats'}
      <Stats />
    {:else}
      <Settings />
    {/if}
  </main>
</div>

<nav class="tabbar" aria-label="Main">
  {#each nav as item}
    <button class="tab" class:active={app.route === item.route} onclick={() => go(item.route)}>
      <Icon name={item.icon} size={20} />
      <span>{item.label}</span>
    </button>
  {/each}
</nav>

{#if app.toast}
  <div class="toast" role="status">{app.toast}</div>
{/if}

<style>
  .shell {
    display: grid;
    grid-template-columns: 224px minmax(0, 1fr);
    min-height: 100dvh;
  }

  .sidebar {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 20px 14px;
    background: var(--bg-2);
    border-right: 1px solid var(--line);
    position: sticky;
    top: 0;
    height: 100dvh;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 6px 10px;
  }

  .brand .mark {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 10px;
    background: color-mix(in srgb, var(--accent) 20%, transparent);
    color: var(--accent);
    font-size: 20px;
  }

  .brand strong {
    display: block;
    font-size: 15px;
    letter-spacing: -0.01em;
  }

  .brand small {
    display: block;
    font-size: 11px;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.12em;
  }

  .sidebar nav {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border-radius: 9px;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-weight: 550;
    cursor: pointer;
    text-align: left;
  }

  .nav-item:hover {
    background: var(--panel);
    color: var(--text);
  }

  .nav-item.active {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    color: var(--accent);
  }

  .side-foot {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .tags {
    display: flex;
    gap: 6px;
  }

  .account {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 8px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--panel);
    color: var(--text);
    text-align: left;
    cursor: pointer;
    min-width: 0;
  }

  .account:hover {
    border-color: color-mix(in srgb, var(--accent) 40%, var(--line));
  }

  .avatar {
    width: 30px;
    height: 30px;
    border-radius: 50%;
    flex: none;
    object-fit: cover;
    border: 1px solid var(--line);
  }

  .avatar.fallback {
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    color: var(--accent);
    font-weight: 700;
    font-size: 13px;
  }

  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.25;
  }

  .who strong,
  .who small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .who strong {
    font-size: 13px;
  }

  .who small {
    font-size: 11px;
    color: var(--muted);
  }

  .main {
    padding: 26px clamp(16px, 4vw, 42px) 84px;
    min-width: 0;
  }

  .tabbar {
    display: none;
  }

  .toast {
    position: fixed;
    left: 50%;
    bottom: 84px;
    transform: translateX(-50%);
    background: var(--panel-2);
    border: 1px solid var(--line);
    color: var(--text);
    padding: 10px 16px;
    border-radius: 999px;
    font-size: 14px;
    box-shadow: 0 12px 30px rgb(0 0 0 / 40%);
    z-index: 40;
  }

  @media (max-width: 860px) {
    .shell {
      grid-template-columns: minmax(0, 1fr);
    }

    .sidebar {
      display: none;
    }

    .main {
      padding: calc(16px + env(safe-area-inset-top)) 14px 96px;
    }

    .tabbar {
      display: flex;
      flex-direction: row;
      position: fixed;
      inset: auto 0 0 0;
      background: color-mix(in srgb, var(--bg-2) 92%, transparent);
      backdrop-filter: blur(12px);
      border-top: 1px solid var(--line);
      padding: 6px 8px calc(6px + env(safe-area-inset-bottom));
      z-index: 30;
    }

    .tab {
      flex: 1;
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 3px;
      padding: 6px 0;
      border: 0;
      background: transparent;
      color: var(--muted);
      font-size: 11px;
      border-radius: 10px;
    }

    .tab.active {
      color: var(--accent);
    }
  }
</style>
