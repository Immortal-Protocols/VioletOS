import json,marshal,sys
source='def total(n):\n    return sum(i*i for i in range(n))\nanswer = total(6)\n'
code=compile(source,'on_violet_control.py','exec')
namespace={};exec(code,namespace)
assert namespace['answer']==55
try:compile('def broken(:\n','invalid.py','exec')
except SyntaxError:invalid_rejected=True
else:invalid_rejected=False
assert invalid_rejected
with open('/data/pcontrol.control.pyc','wb') as f:marshal.dump(code,f)
print('PYTHON-COMPILE-OK',sys.version.split()[0],namespace['answer'],'syntax-error-rejected',flush=True)
