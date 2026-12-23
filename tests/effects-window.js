(() => {
 const post=message=>window.ipc.postMessage(message)
 const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms))
 let native={}
 addEventListener('ember-window-state',event=>native=event.detail)
 async function waitFor(test,label){
  for(let i=0;i<100;i++){if(test())return;await sleep(50)}
  throw Error(label+' '+JSON.stringify({native,effects:document.body.dataset.effects,visible:document.body.dataset.effectsVisible,hidden:document.hidden,reduced:matchMedia('(prefers-reduced-motion: reduce)').matches,still:document.body.classList.contains('still')}))
 }
 const snow=()=>document.getElementById('snowfall')
 const paused=()=>document.body.dataset.effects==='paused'
 const activeEffects=()=>document.body.dataset.effectsVisible==='true'&&getComputedStyle(snow()).display!=='none'&&document.body.dataset.effects===(matchMedia('(prefers-reduced-motion: reduce)').matches?'paused':'running')
 ;(async()=>{
  await waitFor(()=>document.getElementById('startup')?.hidden,'startup')
  state.preferences={...state.preferences,snow:'on',borderGlow:'vivid',motion:'auto'};styleApp()
  post('effects-state');await waitFor(()=>typeof native.maximized==='boolean','initial native state')
  if(native.maximized)post('max')
  post('effects-webview-focus')
  await waitFor(()=>!native.maximized&&native.focused&&activeEffects(),'active normal WebView must display effects')
  post('max')
  // Require actual foreground state and visible decorations unconditionally.
  // Respect the runner's OS reduced-motion setting; movement is checked below
  // when enabled, and independently in the Chromium animation regression.
  await waitFor(()=>native.maximized&&native.focused&&!native.minimized&&activeEffects(),'active maximized WebView must display effects')
  document.getElementById('search')?.focus()
  dispatchEvent(new Event('blur'));post('effects-state')
  await sleep(900)
  if(!activeEffects())throw Error('WebView child keyboard focus hid or incorrectly paused decorations')
  if(!matchMedia('(prefers-reduced-motion: reduce)').matches){
   const flake=snow().querySelector('i'),glow=document.getElementById('borderGlow')
   const a=getComputedStyle(flake).transform,b=getComputedStyle(glow,'::before').transform
   await sleep(200)
   if(a===getComputedStyle(flake).transform||b===getComputedStyle(glow,'::before').transform)throw Error('Snow or flame animation is not moving')
  }
  post('effects-other-window')
  await waitFor(()=>!native.focused&&paused()&&getComputedStyle(snow()).display==='none','inactive app must pause')
  post('effects-webview-focus')
  await waitFor(()=>native.focused&&activeEffects(),'reactivated WebView must resume')
  post('max');await waitFor(()=>!native.maximized&&native.focused&&activeEffects(),'normal window must keep effects visible')
  post('min');await waitFor(()=>native.minimized&&paused(),'minimized window must pause')
  post('show');post('effects-webview-focus');await waitFor(()=>!native.minimized&&!native.maximized&&native.focused&&activeEffects(),'normal window must resume after minimize')
  post('max');post('effects-webview-focus');await waitFor(()=>native.maximized&&native.focused&&activeEffects(),'maximize after restore must resume')
  post('ready')
 })().catch(error=>post('effects-error:'+error.message))
})()
