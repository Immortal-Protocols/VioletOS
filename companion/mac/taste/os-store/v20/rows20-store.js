// Version 20. [number, id, name, mount, width]
'use strict'
;(window.ROWS20 ||= []).push(() => {
  group20('To have in the OS Store', [
    [580, 'st20-first', 'The first page', first20],
    [581, 'st20-card', 'Card', card20],
  ])
  group20('OS Store: a change', [
    [582, 'st20-wipe', 'Yours and theirs', paper20],
    [583, 'st20-made', "Somebody else's", made20],
  ])
  if (SOLO11?.startsWith('st20-see-')) group20('OS Store: a change', [[599, SOLO11, 'What its pictures show', see20(SOLO11.slice(9))]])
})
