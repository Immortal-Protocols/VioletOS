// Play Leander's unmodified Cinematic browser release on a fixed 60 Hz clock.
// Supply Playwright Core on NODE_PATH. The canvas exports its own pixels.
const {chromium}=require('playwright-core');
const {pathToFileURL}=require('node:url');
const fs=require('node:fs'), path=require('node:path'), crypto=require('node:crypto');
const [src,out]=process.argv.slice(2);
(async()=>{
 const browser=await chromium.launch({channel:'chrome',headless:true});
 try{
  fs.mkdirSync(out,{recursive:true});
  const page=await browser.newPage({viewport:{width:360,height:764},hasTouch:true,deviceScaleFactor:2,isMobile:true});
  page.on('pageerror', e=>console.error(String(e)));
  await page.addInitScript(()=>{
   const load=WebAssembly.instantiate;
   WebAssembly.instantiate=async(...args)=>{
    const result=await load(...args);
    if(result.instance?.exports?.menuAction)window.game=result.instance.exports;
    return result;
   };
   window.requestAnimationFrame=fn=>{if(fn.name==='frame')window.paint=fn;return 1;};
  });
  await page.goto(pathToFileURL(path.resolve(src)).href);
  await page.waitForFunction(()=>window.game && window.paint,null,{polling:50,timeout:7000});
  const hash=crypto.createHash('sha256').update(fs.readFileSync(src)).digest('hex');
  const data={sha256:hash,frames:{}};
  for(const n of [0,30,180,330,360,390,420,450,480,510,540]){
   const {image,...state}=await page.evaluate(n=>{
    const g=window.game;
    if(n===0){
      g.sceneScale(1);
      window.paint(1);
      window.frameNumber=0;
    }else{
      if(!window.frameNumber)g.menuAction(1);
      while(window.frameNumber<n){
       g.sceneScale(1);
       window.paint(1+1000*(++window.frameNumber)/60);
      }
    }
    const canvas=document.querySelector('canvas');
    return {image:canvas.toDataURL(),w:canvas.width,h:canvas.height,scene:g.status(27),phase:g.status(28),dist:g.status(4),mass:g.status(1),mode:g.status(0),touch:g.status(29),rw:g.status(55),rh:g.status(56)};
   },n);
   if(state.w!==720||state.h!==1528||state.mode!==(n?1:0))throw Error(JSON.stringify(state));
   data.frames[n]=state;console.log(n,JSON.stringify(state));
   fs.writeFileSync(path.join(out,'browser-'+n+'.png'),Buffer.from(image.split(',')[1],'base64'));
  }
  fs.writeFileSync(path.join(out,'browser.json'),JSON.stringify(data,null,2));
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1;});
