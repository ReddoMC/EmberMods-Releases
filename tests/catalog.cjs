// Run the actual installer planner without making requests or writing a profile.
const assert = require('node:assert/strict')
const games = require('../src/games.json')
const packs = require('../src/loaders.json')
const catalog = require('./catalog.json')

module.exports = async function checkCatalog(JSDOM, html) {
 const dom = new JSDOM(html, {runScripts:'outside-only', url:'http://localhost/'})
 const w = dom.window
 try {
  w.eval(w.document.querySelector('script').textContent.replace(/\nstartup\(\)\s*$/, '') + `
    api=async()=>true
    ask=async()=>true
    render=save=note=()=>{}
    window.plan=async(game,ids,keys,dependencies)=>{
      g=game
      state={[g.id]:{current:'Default',profiles:{Default:{}}}}
      bepPacks=ids
      loaders=new Set(g.packs||ids)
      records=[...keys,'Test-Plugin'].map(key=>({key,name:key,versions:[['1.0.0',key==='Test-Plugin'?dependencies:[],1]]}))
      await install('Test-Plugin')
      return Object.keys(mods()).sort().join(',')
    }
  `)
  for(const row of catalog){
   const g=games[row.id]
   const plan=(...deps)=>w.plan(g,packs,row.packs,deps.map(k=>k+'-1.0.0'))
   const expected=(...keys)=>['Test-Plugin',...keys].sort().join(',')
   if(g.loader==='none')assert.equal(await plan(),expected())
   else if(!row.packs.length){
    assert.equal(g.name,'Disco Elysium')
    assert.equal(await plan(),expected())
   }else if(g.loader==='bepisloader'){
    assert.equal(await plan(),expected('ResoniteModding-BepisLoader'))
    assert.equal(await plan('ResoniteModding-BepInExRenderer'),expected(...row.packs))
   }else{
    if(g.defaultPack||row.packs.length===1)
     assert.equal(await plan(),expected(g.defaultPack||row.packs[0]),g.name)
    else await assert.rejects(plan(),/loader/)
    for(const key of row.packs)assert.equal(await plan(key),expected(key),g.name)
    for(const [old,key] of Object.entries(g.loaderAliases||{}))
     assert.equal(await plan(old),expected(key),g.name)
    if(row.packs.length>1)await assert.rejects(plan(...row.packs),/Conflicting loaders/)
   }
  }
 } finally { dom.window.close() }
}
