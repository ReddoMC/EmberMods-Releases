const assert=require('node:assert/strict')
module.exports=async function testDetect(JSDOM,html){
 const dom=new JSDOM(html,{runScripts:'outside-only',url:'http://localhost/'})
 const w=dom.window
 try{
  w.eval(w.document.querySelector('script').textContent.replace(/\nstartup\(\)\s*$/, '')+`
    window.exercise=async()=>{
     g={id:0,name:'Example',loader:'bepinex'}
     const original=Object.fromEntries(['Team-Loader','Team-A','Team-B','Team-C','Team-D'].map(k=>[k,{full:k+'-1.0.0',name:k,deps:[]}]))
     original['Team-B'].deps=['Team-A-1.0.0']
     state={0:{current:'Original',profiles:{Original:original}}}
     loaders=new Set(['Team-Loader'])
     let rejected=false
     try{toggleGroup(['Team-A'],false)}catch{rejected=true}
     if(!rejected||original['Team-A'].off)throw Error('Missing dependency guard')
     ask=ready=async()=>true
     save=note=shell=()=>{}
     sheet.close=()=>{}
     sheet.showModal=()=>{sheet.open=true}
     api=async(op,args)=>{
      if(op!=='profileAction'||args.action!=='duplicate')throw Error('Expected duplicate')
      const copy=JSON.parse(JSON.stringify(state))
      copy[0].profiles[args.name]=JSON.parse(JSON.stringify(original))
      copy[0].current=args.name
      return {state:copy}
     }
     await beginTrial()
     if(!mods()['Team-C'].off||mods()['Team-Loader'].off)throw Error('Bad starting split')
     await trialStep(library().detectTrial,false)
     await trialStep(library().detectTrial,true)
     if(!library().detectTrial.stuck)throw Error('Expected single candidate')
     if(JSON.stringify(original)!==JSON.stringify(library().profiles.Original))throw Error('Modified original')
     return library().detectTrial.pool.join(',')
    }
  `)
  assert.equal(await w.exercise(),'Team-C')
 } finally{dom.window.close()}
}
