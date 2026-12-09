// node tools/chess_reference.mjs [faceplate-repo] > apps/open/chess/src/reference.txt
//
// The rules and the phone's way of playing as the design's own code has them (Faceplate os/apps/chess.js: moves,
// play, think), run here on positions of games played at random, so the handset's rules.rs and think.rs can be held
// to them move for move (apps/open/chess/src/main.rs, tests `the_rules_are_the_designs` and
// `violet_answers_as_the_design_does`). Each line: the board (a8 … h1, capitals White), the side to move (w or b),
// castling (KQkq or -), the square that may be taken in passing (or -), whether the side to move is in check, every
// legal move in the order chess.js lists them (from-to, with q when a pawn reaches the far row), and the move the
// phone answers with at depth 3 with its chances held still (Math.random at 0: the first of its best), or - when
// there is none.
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { homedir } from 'node:os';

const repo = process.argv[2] || resolve(homedir(), 'Desktop/CLAUDE CODE/faceplate');
const source = readFileSync(resolve(repo, 'os/apps/chess.js'), 'utf8');
// the rules and think(): from the table of values to the application itself
const from = source.indexOf('const VALUE'), to = source.indexOf('export default');
const { moves, play, think, inCheck } = Function(`${source.slice(from, to)}; return { moves, play, think, inCheck };`)();
Math.random = () => 0;
let seed = 2025;
const rnd = (n) => { seed = (seed * 16807) % 2147483647; return seed % n; };
const name = (m) => `${m.from}-${m.to}${m.queen ? 'q' : ''}`;
const lines = [];
const seen = new Set();
const keep = (pos) => {
  const key = `${pos.b} ${pos.turn} ${pos.castle} ${pos.ep}`;
  if (seen.has(key)) return;
  seen.add(key);
  const list = moves(pos), best = list.length ? think(pos, 3) : null;
  lines.push([pos.b, pos.turn === 1 ? 'w' : 'b', pos.castle || '-', pos.ep < 0 ? '-' : pos.ep, inCheck(pos) ? 1 : 0, list.map(name).join(',') || '-', best ? name(best) : '-'].join(' '));
};
// games at random, each position of the first plies kept, and some further on; then a few chosen ones
for (let game = 0; game < 14; game++) {
  let pos = { b: 'rnbqkbnrpppppppp' + '.'.repeat(32) + 'PPPPPPPPRNBQKBNR', turn: 1, castle: 'KQkq', ep: -1 };
  for (let ply = 0; ply < 90; ply++) {
    const list = moves(pos);
    if (ply % 7 === game % 7 || !list.length) keep(pos);
    if (!list.length) break;
    // half the time the phone's own choice, else any move: games that are played and games that wander
    const m = rnd(2) ? think(pos, 1) : list[rnd(list.length)];
    pos = play(pos, m.queen ? { ...m, piece: 'q' } : m);
  }
}
const chosen = [
  // castling both ways open, a pawn that may be taken in passing, a pawn about to become a queen, mate, stalemate
  { b: 'r...k..r' + 'pppq.ppp' + '..n..n..' + '...pP...' + '........' + '..N..N..' + 'PPPQ.PPP' + 'R...K..R', turn: 1, castle: 'KQkq', ep: 19 },
  { b: '....k...' + '.P......' + '........' + '........' + '........' + '........' + '......p.' + '....K...', turn: 1, castle: '', ep: -1 },
  { b: 'rnb.kbnr' + 'pppp.ppp' + '........' + '....p...' + '......Pq' + '.....P..' + 'PPPPP..P' + 'RNBQKBNR', turn: 1, castle: 'KQkq', ep: -1 },
  { b: 'k.......' + '..Q.....' + '.K......' + '........' + '........' + '........' + '........' + '........', turn: -1, castle: '', ep: -1 },
  { b: '......k.' + '.....ppp' + '........' + '........' + '........' + '........' + '........' + 'R.....K.', turn: 1, castle: '', ep: -1 },
];
for (const pos of chosen) keep(pos);
process.stdout.write(lines.join('\n') + '\n');
console.error(`${lines.length} positions`);
