import { mount } from 'svelte';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import './styles/tokens.css';
import './styles/global.css';
import App from './App.svelte';
import Settings from './Settings.svelte';

const target = document.getElementById('app');
if (!target) throw new Error('#app not found');

// One bundle, two windows. The window label decides; the hash is a fallback
// for previews in a normal browser.
function isSettingsWindow(): boolean {
  try {
    return getCurrentWebviewWindow().label === 'settings';
  } catch {
    return window.location.hash === '#settings';
  }
}

const root = isSettingsWindow() ? Settings : App;

export default mount(root, { target });
