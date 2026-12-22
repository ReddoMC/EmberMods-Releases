const fs=require('node:fs'),assert=require('node:assert/strict')
const {JSDOM}=require('../.dependencies/node_modules/jsdom')
const html=fs.readFileSync('src/index.html','utf8').replace('/* feature-script */',()=>fs.readFileSync('src/features.js','utf8')).replace('/* feature-styles */',()=>fs.readFileSync('src/features.css','utf8'))
const dom=new JSDOM(html,{runScripts:'outside-only',url:'http://localhost/'})
const w=dom.window,$=q=>w.document.querySelector(q)
w.scrollTo=()=>{}
w.HTMLDialogElement.prototype.showModal=function(){this.open=true}
w.HTMLDialogElement.prototype.close=function(){this.open=false;this.onclose?.()}
let account=null,version='1.0',saved
const downloads=[],messages=[]
w.ipc={postMessage:s=>{messages.push(s);if(s.startsWith('nxOpen:'))w.nxResult('nxm://slimerancher/mods/5/files/9?key=abc&expires=11')}}
w.fetch=async(_,args)=>{
 const m=JSON.parse(args.body)
 if(m.op==='save')saved=m.state
 if(m.op==='nxLogin')account=false
 if(m.op==='nxDownload')downloads.push(m)
 const data={games:[{id:0,name:'Slime Rancher',provider:'nexus',loader:'srml',exe:['SlimeRancher.exe']},{id:1,name:'Muck',loader:'bepinex',exe:['Muck.exe']}],loaders:[],load:{},installed:{},activity:{games:{}},openRequest:null,detect:null,save:true,checkUpdate:{available:false},nxCatalog:{totalCount:1,nodes:[{modId:5,name:'Pink Slime',author:'Owner',version}]},nxDetail:{modRequirements:{nexusRequirements:{nodes:[]}},description:'<script>test</script>'},nxFiles:[{file_id:9,file_name:'pink.zip',name:'Pink',category_id:1,version}],nxAccount:account,nxLogin:false,nxDownload:true}
 assert(Object.hasOwn(data,m.op),m.op)
 return {ok:true,json:async()=>data[m.op]}
}
const wait=()=>new Promise(r=>setTimeout(r,35))
async function click(q){assert($(q),q+' missing '+$('#status').textContent);$(q).click();await wait()}
;(async()=>{
 w.eval($('script').textContent);await wait()
 assert($('.tile .nexus'));assert($('.tile .thunder'))
 await click('[data-id="0"]')
 await click('.modTitle')
 assert($('.nxDescription'));assert(!$('.nxDescription script'))
 await click('#nxChoose')
 assert($('#nxKey'));assert.equal(downloads.length,0)
 $('#nxKey').value='example-private-token'
 await click('#nxContinue');await click('#nxContinue')
 assert.equal(downloads.length,1);assert(messages.includes('nxOpen:5:9'));assert(messages.includes('nxClose'))
 assert(!JSON.stringify(saved).includes('example-private-token'))
 assert($('.installedButton'))
 version='1.2';account=true
 await click('#refresh');await click('.updateAction');await click('#nxContinue')
 assert.equal(downloads.length,2);assert.equal(downloads[1].uri,'')
 await click('nav button:nth-child(2)');await click('[data-op="toggle"]')
 assert(saved[0].profiles.Default['nexus-5'].off)
 console.log('Nexus UI passed: badges, details, account gate, free handoff, Premium update and profiles')
})().finally(()=>w.close())
