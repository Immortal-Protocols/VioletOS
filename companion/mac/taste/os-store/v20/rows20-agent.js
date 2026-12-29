// Version 20. [number, id, name, mount, width]
'use strict'
;(window.ROWS20 ||= []).push(() => {
  const TIDE = { a: { fresh: 1 }, t: 'A tide table for my beach' }
  group20('Violet', [
    [560, 'ag20-keys', 'Model, then effort', agent20({ script: 'keys', telling: (T) => setTimeout(() => T.F.hard.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' })), 120) })],
    [561, 'ag20-bars', 'Effort as bars', agent20({ script: 'keys', how: 'bars' })],
    [562, 'ag20-mod', 'Mod an app', agent20({ script: 'mod', telling: (T) => T.go('pick') })],
    [563, 'ag20-flower', 'The flower', agent20({ script: 'made', made: flowerIn20, telling: (T) => T.go('build', { ...TIDE, stands: 2 }) })],
    [564, 'ag20-plant', 'The plant', agent20({ script: 'made', made: plantIn20, telling: (T) => T.go('build', { ...TIDE, stands: 3 }) })],
    [565, 'ag20-many', 'With nine steps', agent20({ script: 'many', made: plantIn20, telling: (T) => T.go('build', { ...TIDE, job: MANY20, stands: 7 }) })],
    [566, 'ag20-fails', 'When it fails', agent20({ script: 'fails', made: plantIn20, telling: (T) => T.go('build', { ...TIDE, stands: 2, bad: 1 }) })],
  ])
})
