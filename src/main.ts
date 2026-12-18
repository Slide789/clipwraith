import { mount } from 'svelte';
import './styles/tokens.css';
import './styles/global.css';
import App from './App.svelte';
import Settings from './Settings.svelte';

const target = document.getElementById('app');
if (!target) throw new Error('#app not found');

// One bundle, two windows: the settings window loads index.html#settings.
const root = window.location.hash === '#settings' ? Settings : App;

export default mount(root, { target });
