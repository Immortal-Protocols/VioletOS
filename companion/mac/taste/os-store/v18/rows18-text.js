// Version 18: text one can take hold of, group by group. [number, id, name, mount, width]
'use strict'
;(window.ROWS18 ||= []).push(() => {
  const TEA = 'Make a tea timer that rings twice and runs down in the top hedge'
  group18('Text', [
    [490, 'x18-drop', 'Taken, a drop at each end', chat18()], [491, 'x18-one', 'One shape, its ends too', chat18({ look: 'one', tone: '#3c3c3c' }, plays18.short)], [492, 'x18-bar', 'Only two bars', chat18({ look: 'bar' }, plays18.short)],
    [493, 'x18-list', 'The menu as a column', chat18({ menu: 'list' }, plays18.short)], [494, 'x18-foot', 'A letter over the finger', field18({}, TEA, plays18.letter)], [495, 'x18-head', 'The same, without a foot', field18({ foot: false }, TEA, plays18.letter)],
    [496, 'x18-write', 'Typed over, put in, taken back', field18({}, TEA, plays18.write)], [497, 'x18-space', 'The space bar leads the caret', field18({}, TEA, plays18.space)], [498, 'x18-page', 'On a white page', page18({}, plays18.page)], [499, 'x18-pass', 'A password: only Paste', pass18],
  ])
})
