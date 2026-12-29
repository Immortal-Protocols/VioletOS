// Version 11: what stands on the canvas, row by row. The newest first; inside a row the one to take stands first.
'use strict'
window.ROWS11 = [() => {
  new11('App Store', 'Games, tools, media, other, at your thumb. Push the page sideways, or tap. The phone key leads to your apps.', [
    ['as-bar', 'App Store', store11({ bar: 'bar' })], ['as-signs', 'A larger bar, with signs', store11({ bar: 'signs' })], ['as-title', 'The category as the title', store11({ bar: 'title' })], ['as-mid', 'Search in the middle', store11({ bar: 'mid' })]])
  new11('My apps', 'Behind the phone key. What is on the phone, and under it what you made, with its downloads.', [
    ['my-list', 'My apps', store11({ at: 'my' })], ['my-bars', 'One of mine, by version', store11({ at: 'mine:sunslip' })], ['my-curve', 'One of mine, by day', store11({ at: 'mine:sunslip', data: 'curve' })], ['my-lead', 'Leaderboard', store11({ at: 'lead' })], ['my-none', 'Nothing made yet', store11({ at: 'my', none: true })], ['my-edit', 'Edit', store11({ at: 'edit:sunslip' })], ['my-add', 'Add an app', store11({ at: 'add' })], ['my-app', 'An app', store11({ at: 'app:sunslip' })]])
  new11('Agent', 'The field has two rows, with the model in it. The ring is one: it goes from the page into the answer. Type, talk, tap.', [
    ['ag-ring', 'The ring in the middle', agent11()], ['ag-small', 'What is going on', agent11({ look: 'small' })], ['ag-field', 'Only the field', agent11({ look: 'field' })], ['ag-type', 'Writing', agent11({ at: 'type' })], ['ag-chat', 'Typed, so it writes', agent11({ at: 'chat' })], ['ag-voice', 'Listening', agent11({ at: 'voice' })], ['ag-speak', 'Spoken, so it speaks', agent11({ at: 'speak' })]])
  new11('Home and the agent', 'Swipe in from the right edge, hold the key at the side, or tap the word at the top edge. While it builds, the app grows as a tile.', [
    ['hm-build', 'It builds', home11({ build: 1 }), 464], ['hm-swipe', 'In from the right edge', home11({ word: 'thinking' }), 464]])
  new11('Agent: the model', 'A menu is its key grown large, and goes back into it.', [
    ['ag-model', 'Model, in the field', agent11({ at: 'model' })], ['ag-over', 'Over the field', agent11({ at: 'model', pick: 'over' })], ['ag-head', 'In the head', agent11({ at: 'model', pick: 'head' })], ['ag-plus', 'Plus', agent11({ at: 'plus' })], ['ag-app', 'An app, to change it', agent11({ at: 'app' })], ['ag-dict', 'Dictating', agent11({ at: 'dictate' })]])
  new11('Agent: it builds', 'It says what it would do, builds it, and asks before it installs.', [
    ['ag-plan', 'What it would do', agent11({ at: 'plan' })], ['ag-work', 'Working: the flower in the ring', agent11({ at: 'work' })], ['ag-workp', 'Working: the flower in the phone', agent11({ at: 'work', flower: 'phone' })], ['ag-card', 'Working, seen from the chat', agent11({ at: 'card' })], ['ag-ask', 'Install it?', agent11({ at: 'ask' })], ['ag-fail', 'It did not work', agent11({ at: 'fail' })]])
  new11('Agent: your Mac', '', [
    ['ag-pair', 'Not paired', agent11({ st: { mac: 0 } })], ['ag-mac', 'Your Mac', agent11({ at: 'amac' })], ['ag-unpair', 'Unpair', agent11({ at: 'amac>unpair' })], ['ag-chats', 'Chats', agent11({ at: 'chats' })]])
  new11('Agent: what lives in it', 'The ring in its states, large and as small as beside a line. The flower grows with the real share of the build.', [['rg-all', 'The ring', rings11], ['fl-all', 'The flower', flowers11]])
  new11('Sliders', 'Three that feel different. Soft: it gives and swings. A fader: heavy, with a hard stop. A comb: it rings.', [
    ['sl-a-vol', 'Soft: volume', volume11('A'), 464], ['sl-a-pull', 'Soft: pulled down', pulled11('A')], ['sl-a-set', 'Soft: in Settings', row11s('A')],
    ['sl-b-vol', 'Fader: volume', volume11('B'), 464], ['sl-b-pull', 'Fader: pulled down', pulled11('B')], ['sl-b-set', 'Fader: in Settings', row11s('B')],
    ['sl-c-vol', 'Comb: volume', volume11('C'), 464], ['sl-c-pull', 'Comb: pulled down', pulled11('C')], ['sl-c-set', 'Comb: in Settings', row11s('C')]])
  new11('The liquid on a dark page', 'One colour for all of it. At rest it is black, round the camera.', [
    ['dk-grey', 'One grey', dark11('grey')], ['dk-line', 'Black, with a line', dark11('line')]])
  new11('Settings', 'Every group has a label. Under each name is what it is now. Tap a row, pull the page, search at the foot.', [
    ['se-first', 'Settings', set11()], ['se-places', 'Eight places', set11({ first: 'places' })], ['se-dark', 'Dark', set11({ st: { dark: 1 } })], ['se-find', 'Search', set11({ q: 'pa' })], ['se-none', 'Nothing found', set11({ q: 'hotspots' })]])
  new11('Settings: connections and display', '', [
    ['se-wifi', 'Wi-Fi', set11({ at: 'wifi' })], ['se-bt', 'Bluetooth', set11({ at: 'bt' })], ['se-data', 'Mobile data', set11({ at: 'data' })], ['se-relay', 'iPhone internet', set11({ at: 'relay', st: { relay: 1 } })], ['se-display', 'Display', set11({ at: 'display' })], ['se-home', 'Home screen', set11({ at: 'home' })], ['se-sound', 'Sound', set11({ at: 'sound' })]])
  new11('Settings: Violet and privacy', '', [
    ['se-agent', 'Agent', set11({ at: 'agent' })], ['se-model', 'Model', set11({ at: 'model' })], ['se-pass', 'Passcode', set11({ at: 'pass' })], ['se-code', 'Change passcode', set11({ at: 'pass>code' })], ['se-finger', 'Fingerprint', set11({ at: 'finger' })], ['se-perm', 'App permissions', set11({ at: 'perm' })], ['se-shield', 'Violet Shield', set11({ at: 'shield', st: { shield: 1 } })], ['se-usb', 'USB access', set11({ at: 'usb' })]])
  new11('Settings: phone', '', [
    ['se-apps', 'Apps', set11({ at: 'apps' })], ['se-app', 'One app', set11({ at: 'apps>app:12' })], ['se-bat', 'Battery', set11({ at: 'bat' })], ['se-store', 'Storage', set11({ at: 'store' })], ['se-up', 'Software update', set11({ at: 'up' })], ['se-time', 'Date and time', set11({ at: 'time' })], ['se-about', 'About', set11({ at: 'about' })]])
}]
