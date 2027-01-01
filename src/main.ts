import '@fontsource-variable/space-grotesk';
import '@fontsource/jersey-15/latin.css';
import '@fontsource/jetbrains-mono/latin.css';
import { mount } from 'svelte';
import App from './App.svelte';
import './app.css';

const target = document.getElementById('app');
if (target) {
  mount(App, { target });
}
