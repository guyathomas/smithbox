/** The page of `app/examples/frame_speed`, which measures how fast pictures get to the page. */
import { mount } from 'svelte'
import { callApp } from '$lib/api'
import FrameSpeed from './FrameSpeed.svelte'
import { tryStrict } from './strict'

if (location.hash === '#strict') void tryStrict().then((result) => callApp('frame-speed/tell', result))
else mount(FrameSpeed, { target: document.getElementById('app')! })
