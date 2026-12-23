(() => {
 let stage=0
 const post=message=>window.ipc.postMessage(message)
 const timer=setInterval(()=>{
  if(!document.getElementById('startup')?.hidden)return
  clearInterval(timer)
  state.preferences={...state.preferences,snow:'on',borderGlow:'vivid'};styleApp()
  addEventListener('ember-window-state',event=>{
   try{
    const p=event.detail,paused=document.body.dataset.effects==='paused'
    if((!p.maximized||!p.focused||p.minimized)&&!paused)throw Error('Effects running in inactive/restored window')
    if(!p.maximized&&getComputedStyle(document.getElementById('snowfall')).display!=='none')throw Error('Snow visible in restored window')
    if(stage===0&&!p.maximized&&!p.minimized){stage=1;post('max')}
    else if(stage===1&&p.maximized&&!p.minimized){
     if(p.focused&&!document.hidden&&!matchMedia('(prefers-reduced-motion: reduce)').matches&&paused)throw Error('Maximized focused effects did not resume')
     stage=2;post('max')
    }else if(stage===2&&!p.maximized&&!p.minimized){stage=3;post('min')}
    else if(stage===3&&p.minimized){stage=4;post('show')}
    else if(stage===4&&!p.maximized&&!p.minimized){post('ready')}
   }catch(error){post('effects-error:'+error.message)}
  })
  post('effects-state')
 },100)
})()
