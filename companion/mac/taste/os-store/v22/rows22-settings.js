// from: v22/settings/signs.js
;(window.ROWS22 ||= []).push(() => {
  group22('Settings: the first page', [
    [670, 'se22-rows', 'Twelve rows, what matters first', set22('root')],
    [671, 'se22-five', 'Five that open', set22('five')],
    [672, 'se22-told', 'The phone tells', set22('told')],
    [697, 'se22-now', 'When something is the matter', set22('root', { dark: 1, s: { net: '', wifi: 0, data: 0, low: 1, update: 0 }, loop: 'now' })],
  ])
  group22('Settings: connections', [
    [673, 'se22-wifi', 'Wi-Fi', set22('wifi')],
    [674, 'se22-join', 'A password', set22('join', { net: 'VIOLET HOME', s: { typed: 'violet' } })],
    [675, 'se22-bt', 'Bluetooth', set22('bt')],
    [676, 'se22-nobt', 'Bluetooth, not built yet', set22('nobt')],
    [677, 'se22-data', 'Mobile data', set22('data')],
    [678, 'se22-pin', 'A SIM card that is locked', set22('data', { s: { sim: 'pin', pin: '12' }, loop: 'pin' })],
    [679, 'se22-relay', 'Your iPhone', set22('relay')],
  ])
  group22('Settings: display and sound', [
    [680, 'se22-display', 'Display', set22('display')],
    [681, 'se22-night', 'Display, dark, own hours', set22('display', { dark: 1, s: { when: 2, night: 1 }, loop: 'night' })],
    [682, 'se22-sound', 'Sound', set22('sound')],
    [683, 'se22-home', 'Home screen', set22('home', { s: { key: 1, field: 1 } })],
  ])
  group22('Settings: Violet and what is locked', [
    [684, 'se22-violet', 'Violet', set22('violet')],
    [699, 'se22-nomac', 'Violet, without a Mac', set22('violet', { s: { mac: 0 }, loop: '' })],
    [685, 'se22-lock', 'Lock', set22('lock')],
    [686, 'se22-add', 'A new finger', set22('add')],
    [687, 'se22-apps', 'Apps', set22('apps')],
    [688, 'se22-shield', 'Apps, one was stopped', set22('apps', { s: { shield: 1, stopped: 'Rounds', open: '' }, loop: 'shield' })],
  ])
  group22('Settings: the phone', [
    [689, 'se22-battery', 'Battery', set22('battery')],
    [690, 'se22-storage', 'Storage', set22('storage')],
    [691, 'se22-system', 'System', set22('system')],
    [692, 'se22-update', 'A new version', set22('update', { s: { share: 42 } })],
    [693, 'se22-time', 'Date and time', set22('time')],
    [694, 'se22-dev', 'For developers', set22('dev')],
    [695, 'se22-search', 'Search', set22('search', { s: { q: 'da' } })],
    [696, 'se22-none', 'Nothing found', set22('search', { s: { q: 'sand' }, loop: '' })],
    [698, 'se22-city', 'A city is typed', set22('city', { s: { q: 'ber' } })],
  ])
})
