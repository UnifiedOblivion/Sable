import { mount } from 'svelte'
import './tokens.css'
import './app.css'
import App from './App.svelte'
import Editor from './Editor.svelte'

const win = window as unknown as { __SABLE_MODE__?: string; __OBSIDIAN_MODE__?: string }
const mode = win.__SABLE_MODE__ ?? win.__OBSIDIAN_MODE__
mount(mode === 'editor' ? Editor : App, { target: document.getElementById('app')! })
