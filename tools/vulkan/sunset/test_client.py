"""Run the existing exact-match queue mutation tests against private preset 4."""
from pathlib import Path
import subprocess as sp,sys,json
ROOT=Path(__file__).resolve().parents[3];out=ROOT/'build/vulkan-sunset'
private=out/'client'
if not (private/'config.py').is_file():
    raise SystemExit(print('skipped: needs the private Sunset client (tools/vulkan/sunset)'))
assert (private/'config.py').is_file()
(private/'test_queue.py').write_text((ROOT/'tools/vulkan/play-phone/test_queue.py').read_text())
sp.run([sys.executable,private/'test_queue.py'],check=True)
results=json.loads((out/'client-output/queue-tests.json').read_text())
assert len(results)==11 and all(r['passed'] for r in results)
print('preset4 exact-match queue checks: 11 passed; altered commands and bad push data rejected before ioctl')
