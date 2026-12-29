// Version 18: the agent. [number, id, name, mount, width]
'use strict'
;(window.ROWS18 ||= []).push(() => {
  group18('The agent', [[470, 'ag18-model', 'Choosing the model', agent18({ at: 'model', script: 'model' })], [479, 'ag18-few', 'The same with a Mac that only says who answers', agent18({ at: 'model', macs: 'few', script: 'few' })], [474, 'ag18-new', 'Make a new app', agent18({ script: 'new' })], [475, 'ag18-build', 'It grows while she builds it', agent18({ script: 'build' })], [476, 'ag18-dict', 'Dictating: words only get clear', agent18({ script: 'dictate' })], [477, 'ag18-lean', 'Small keys: they lean to the finger', keys18('lean')], [478, 'ag18-flow', 'Small keys: they flow to the finger', keys18('flow')]])
  group18('Mod an app', [[471, 'ag18-signs', 'Signs, as on Home', agent18({ pick: 'signs', script: 'signs' })], [472, 'ag18-rows', 'Rows', agent18({ pick: 'rows', script: 'rows' })], [473, 'ag18-wheel', 'One in the middle, names on a wheel', agent18({ pick: 'wheel', script: 'wheel' })]])
})
