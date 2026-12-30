"""Incrementally compile Turnip objects, then archive them for static linkage."""
from pathlib import Path
import os,sys,subprocess
ROOT=Path(__file__).resolve().parents[3];tools=ROOT/'build/turnip-tools';out=ROOT/'build/vulkan-cross';subprocess.run([sys.executable,str(Path(__file__).with_name('configure.py')),*sys.argv[1:]],check=True)
# Meson declares a shared library; compile its complete dependency graph's
# object and static-library outputs directly, skipping the shared link.
args=sys.argv[1:]
if '--out' in args:out=Path(args[args.index('--out')+1]).resolve()
build=out/'mbuild';ninja=tools/'.venv/bin/ninja';env=dict(os.environ,PATH=str(tools/'.venv/bin')+os.pathsep+str(tools/'tools/bin')+os.pathsep+os.environ.get('PATH',''))
inputs=subprocess.check_output([ninja,'-C',build,'-t','inputs','src/freedreno/vulkan/libvulkan_freedreno.so'],text=True).splitlines();targets=[s for s in inputs if s.endswith(('.o','.a'))]
subprocess.run([ninja,'-C',build,'-j4',*targets],env=env,check=True)
subprocess.run([sys.executable,str(Path(__file__).with_name('archive.py')),'--out',str(out)],check=True)
