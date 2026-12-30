"""Compare the Rust probe with installed Mac models. No model downloads or device access.
Run with the existing Mac voice environment and pass an output directory.
"""
import json, pathlib, subprocess, sys, wave
import numpy as np
import mlx.core as mx
from mlx_audio.vad import load
from huggingface_hub import snapshot_download
root=pathlib.Path(sys.argv[1]).resolve();root.mkdir(parents=True,exist_ok=True)
model_path=pathlib.Path(snapshot_download('mlx-community/smart-turn-v3',local_files_only=True))
model=load(str(model_path))
phrases=['Open the App Store.','I was thinking that maybe','Make a simple counter app, with a plus button and a minus button.']
references=[]
for i,text in enumerate(phrases):
    aiff=root/f'{i}.aiff';wav=root/f'{i}.wav'
    subprocess.run(['say','-v','Samantha','-o',str(aiff),text],check=True)
    subprocess.run(['afconvert',str(aiff),str(wav),'-f','WAVE','-d','LEI16@16000','-c','1'],check=True)
    with wave.open(str(wav),'rb') as f:
        assert f.getnchannels()==1 and f.getsampwidth()==2 and f.getframerate()==16000
        pcm=np.frombuffer(f.readframes(f.getnframes()),dtype='<i2').astype(np.float32)/32768.
    pcm=np.pad(pcm,(0,16000))
    path=root/f'{i}.f32';pcm.astype('<f4').tofile(path)
    features=model.prepare_input_features(pcm,sample_rate=16000)
    p=float(model(features)[0,0].item())
    np.asarray(features,dtype=np.float32).tofile(root/f'{i}.reference.f32')
    references.append({'file':str(path),'text':text,'probability':p})
(root/'reference.json').write_text(json.dumps({'model_directory':str(model_path),'clips':references},indent=2))
print(json.dumps({'model_directory':str(model_path),'clips':references},indent=2))
