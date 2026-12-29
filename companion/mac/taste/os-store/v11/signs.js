// Version 11: the signs of Settings that neither the phone nor version 10 had, in the same marker's hand (scribbles.js): 6.6 wide on 100.
// The phone has them as pixels: node tools/render_signs.mjs settings
'use strict'
Object.assign(window.SCRIBBLES, {
  // Mobile data: how strong it is
  bars: ['M15 84L15.500 69', 'M38 84L38 53', 'M62 85L61.500 35', 'M85 84L85 16'],
  // iPhone internet: a phone that gives its own away
  relay: ['M14 17C14 13 16 11 20 11L45 11.500C49 12 51 14 51 18L50 83C50 87 48 89 44 89L20 88.500C16 88 14 86 14 82Z', 'M28 78L37 78', 'M65 37C72 44 72 57 65 64', 'M78 24C93 39 93 62 78 77'],
  // Display
  sun: ['M67 50A17 17 0 1 1 33 50A17 17 0 1 1 67 49', 'M50 20L50 9', 'M50 91L50 80', 'M80 50L91 50.500', 'M9 50L20 50', 'M71 29L79 20.500', 'M21 79L29 71', 'M71 71L79 79.500', 'M21 21L29 29'],
  // Model: a block one can take out and put another in its place
  model: ['M50 10L87 30L86 70L50 90L14 70L13 30Z', 'M14 30L50 50L86 30.500', 'M50 51L50 89'],
  // App permissions
  key: ['M52 34A21 21 0 1 1 10 34A21 21 0 1 1 52 33', 'M46 48L87 88', 'M67 68L78 57', 'M79 80L89 70'],
  shield: ['M50 9C61 17 72 21 85 22C86 54 75 77 50 91C26 77 14 54 15 22C28 21 39 17 50 9Z', 'M34 50L46 62L67 38'],
  // USB access: the plug
  cable: ['M33 10L67 10L67 35L33 35Z', 'M44 21L44 24', 'M56 21L56 24', 'M24 36L76 35L75 60C75 68 69 72 62 72L38 72C31 72 25 68 25 60Z', 'M50 73L50 92'],
  // Storage: the box things are put in
  drive: ['M9 18L91 17L90 38L10 39Z', 'M17 39L18 84L82 83L83 39', 'M40 55L60 54.500'],
  // Software update: round again
  update: ['M83 40C78 23 63 13 46 14C29 15 16 28 14 45', 'M85 17L84 41L61 40', 'M17 60C22 77 37 87 54 86C71 85 84 72 86 55', 'M15 83L16 59L39 60'],
  info: ['M90 50A40 40 0 1 1 10 50A40 40 0 1 1 90 49', 'M50 46L50 70', 'M50 29L50.500 30.500'],
  // VPN: a tunnel
  vpn: ['M9 87L10 52C10 28 28 12 50 12C72 12 90 28 90 52L91 87', 'M31 87L31 56C31 43 39 34 50 34C61 34 69 43 69 56L69 87', 'M9 88L92 87'],
})
