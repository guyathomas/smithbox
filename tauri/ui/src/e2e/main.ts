import { mount } from 'svelte'
import RoundTrip from './RoundTrip.svelte'

export default mount(RoundTrip, { target: document.getElementById('app')! })
