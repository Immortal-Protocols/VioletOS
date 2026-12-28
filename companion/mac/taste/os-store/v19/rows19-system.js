// Version 19: everywhere on the phone, and in an app. [number, id, name, mount, width]
'use strict'
;(window.ROWS19 ||= []).push(() => {
  group19('Everywhere', [
    [540, 'sy19-timer', 'Pull down how long', timer19],
    [541, 'sy19-volume', 'The volume branches', volume19, 464],
    [544, 'sy19-mess', 'What belongs together', mess19],
    [545, 'sy19-both', 'Two run together', both19],
  ])
  group19('In an app', [
    [547, 'sy19-past', 'Past the end', past19],
    [550, 'sy19-share', 'Pour it to someone', share19],
    [551, 'sy19-gather', 'Gather, then decide', gather19],
  ])
})
