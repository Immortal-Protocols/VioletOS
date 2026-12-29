// Version 20: the control center and the top edge. [number, id, name, mount, width]
'use strict'
;(window.ROWS20 ||= []).push(() => {
  group20('Control center', [
    [552, 'tp20-hill', 'Side to side', control20({ play: plays20.hill })],
    [553, 'tp20-card', 'The card', control20({ form: CARD20, play: plays20.card })],
  ])
  group20('The top edge', [
    [554, 'tp20-word', 'Her word, her ring', word20],
    [555, 'tp20-copied', 'Copied', copied20],
    [556, 'tp20-charge', 'It charges', charge20],
    [557, 'tp20-try', 'Trying, two keys', try20('body')],
    [558, 'tp20-try2', 'Trying, two drops', try20('drops')],
    [559, 'tp20-thumb', 'At your thumb', thumb20, 400],
  ])
})
