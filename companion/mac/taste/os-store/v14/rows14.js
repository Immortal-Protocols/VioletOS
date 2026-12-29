// Version 14: what stands on the canvas, group by group. [number, id, name, mount, width]
'use strict'
window.ROWS14 = [() => {
  group14('Control center', [[390, 'c14-full', 'As wide as the glass', control14({ form: 'full' })], [391, 'c14-hang', 'Hanging', control14({ form: 'hang' })], [392, 'c14-row', 'Hanging, without the drop', control14({ form: 'hang', drop: false })], [393, 's14-one', 'Light and sound, calmer', slides14]])
  group14('Keys and keyboard', [[394, 'k14-in', 'Keys give in a little', allKeys14(false)], [395, 'k14-up', 'Keys come up a little', allKeys14(true)], [396, 'kb14-drop', 'A letter over the finger', types14(true)], [397, 'kb14-key', 'Only the key answers', types14(false)]])
  group14('Talking and writing', [[398, 't14-bar', 'More room round the ring', agent14()], [399, 't14-dict', 'Dictating, no cursor', agent14({ at: 'dictate' })], [400, 't14-model', 'Choosing the model', agent14({ at: 'model' })]])
  group14('My Violet', [[410, 'm14-apps', 'Your apps, with signs', hub14({ at: 'apps' })], [411, 'm14-batt', 'Battery', hub14({ at: 'battery' })], [412, 'm14-stor', 'Storage', hub14({ at: 'storage' })], [413, 'm14-full', 'Both on the first page', hub14({ first: 'full' })]])
  group14('The top, with more room', [[401, 'e14-word', 'Violet, with a word', states14('violet')], [402, 'e14-split', 'Violet, one on each side', states14('split')], [403, 'e14-small', 'Timer, music, headphones', states14('small')], [404, 'e14-app', 'An app comes', come336], [405, 'e14-open', 'Touched, it flows open', pours14]])
  group14('Looking, tapping, deleting', [[406, 'e14-look', 'Violet looks: one breath', look14('breath')], [407, 'e14-look2', 'Violet looks: only the word', look14('word')], [408, 'e14-tap', 'Violet taps', taps14], [409, 'e14-del', 'Deleting an app', deletes14]])
}]
