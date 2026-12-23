(() => {
 const post=message=>window.ipc.postMessage(message)
 const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms))
 let native={}
 addEventListener('ember-window-state',event=>native=event.detail)
 async function waitFor(test,label){
  for(let i=0;i<100;i++){if(test())return;await sleep(50)}
  throw Error(label+' '+JSON.stringify({native,effects:document.body.dataset.effects,visible:document.body.dataset.effectsVisible,hidden:document.hidden}))
 }
 const snow=()=>document.getElementById('snowfall')
 const paused=()=>document.body.dataset.effects==='paused'
 const running=()=>document.body.dataset.effects==='running'&&getComputedStyle(snow()).display!=='none'
 ;(async()=>{
  await waitFor(()=>document.getElementById('startup')?.hidden,'startup')
  state.preferences={...state.preferences,snow:'on',borderGlow:'vivid',motion:'auto'};styleApp()
  post('effects-state');await waitFor(()=>typeof native.maximized==='boolean','initial native state')
  if(native.maximized)post('max')
  post('effects-webview-focus')
  await waitFor(()=>!native.maximized&&native.focused&&running(),'active normal WebView must animate')
  post('max')
  // This assertion is unconditional: the old test skipped it whenever the
  // broken outer-window focus flag was false, masking the actual regression.
  await waitFor(()=>native.maximized&&native.focused&&!native.minimized&&running(),'active maximized WebView must animate')
  document.getElementById('search')?.focus()
  dispatchEvent(new Event('blur'));post('effects-state')
  await sleep(900)
  if(!running())throw Error('WebView child keyboard focus paused decorations')
  if(!matchMedia('(prefers-reduced-motion: reduce)').matches){
   const flake=snow().querySelector('i'),glow=document.getElementById('borderGlow')
   const a=getComputedStyle(flake).transform,b=getComputedStyle(glow,'::before').transform
   await sleep(200)
   if(a===getComputedStyle(flake).transform||b===getComputedStyle(glow,'::before').transform)throw Error('Snow or flame animation is not moving')
  }
  post('effects-other-window')
  await waitFor(()=>!native.focused&&paused()&&getComputedStyle(snow()).display==='none','inactive app must pause')
  post('effects-webview-focus')
  await waitFor(()=>native.focused&&running(),'reactivated WebView must resume')
  post('max');await waitFor(()=>!native.maximized&&native.focused&&running(),'normal window must keep animating')
  post('min');await waitFor(()=>native.minimized&&paused(),'minimized window must pause')
  post('show');post('effects-webview-focus');await waitFor(()=>!native.minimized&&!native.maximized&&native.focused&&running(),'normal window must resume after minimize')
  post('max');post('effects-webview-focus');await waitFor(()=>native.maximized&&native.focused&&running(),'maximize after restore must resume')
  post('ready')
 })().catch(error=>post('effects-error:'+error.message))
})()
