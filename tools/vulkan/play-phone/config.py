from pathlib import Path
import sys
ROOT=Path(__file__).resolve().parents[3]
GAMES={'neon-run':(1,'vkg-neon','vkfull-neon'),'prism-bounce':(2,'vkg-prism','vkfull-prism'),'moon-lander-vk':(3,'vkg-moon','vkfull-moon')}
def selection():
 slug=sys.argv[sys.argv.index('--game')+1] if '--game' in sys.argv else 'neon-run'
 if slug not in GAMES:raise SystemExit('Unsupported pinned game')
 pipeline,small,full=GAMES[slug];out=ROOT/'build/vulkan-play-phone'
 if slug!='neon-run':out=out/slug
 capture=ROOT/'build/vulkan-template' if slug=='neon-run' else ROOT/'build/vulkan-multi'/slug
 generated=ROOT/'build/vulkan-play' if slug=='neon-run' else capture
 return slug,pipeline,small,full,out,capture,generated
