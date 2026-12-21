const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict')
const temp=fs.mkdtempSync(path.join(require('node:os').tmpdir(),'ember-artwork-'))
const proc=require('node:child_process').spawn(process.argv[2]||'target/release/embermods-preview.exe',['--no-browser'],{env:{...process.env,LOCALAPPDATA:temp},windowsHide:true})
const timer=setTimeout(()=>{proc.kill();process.exitCode=1},30000)
proc.stderr.pipe(process.stderr)
proc.stdout.once('data',async data=>{
try{
 const origin=data.toString().match(/http:\/\/127\.0\.0\.1:\d+/)[0]
 const html=await (await fetch(origin)).text()
 new Function(html.split('<script>')[1].split('</script>')[0])
 assert(html.includes('Upload and create code'))
 const covers=fs.readFileSync('src/assets/covers.txt','utf8').trim().split(/\r?\n/)
 const queue=covers.map((file,id)=>['/cover/'+id,'covers/'+file])
 const audio=await fetch(origin+'/sound.mp3',{headers:{Range:'bytes=12-99'}})
 const soundtrack=fs.readFileSync('src/assets/secret.mp3')
 assert(soundtrack.length>100000,'Release soundtrack is missing or empty')
 assert.equal(audio.status,soundtrack.length>12?206:200);assert(Buffer.from(await audio.arrayBuffer()).equals(soundtrack.length>12?soundtrack.subarray(12,100):soundtrack))
 queue.push(['/sound.mp3','secret.mp3'],['/mark.svg','ember-mods-mark.svg'],['/logo.svg','ember-mods-logo.svg'])
 for(const n of [400,500,600,700])queue.push(['/'+n+'.woff2','poppins-'+n+'.woff2'])
 let index=0
 async function worker(){
 while(index<queue.length){
 const [url,file]=queue[index++]
 const result=await fetch(origin+url)
 assert(result.ok,url)
 assert(Buffer.from(await result.arrayBuffer()).equals(fs.readFileSync(path.join('src/assets',file))),file)
 }}
 await Promise.all([worker(),worker(),worker(),worker()])
 console.log('Packaged server returned all',queue.length,'assets byte-for-byte')
}finally{clearTimeout(timer);proc.kill();fs.rmSync(temp,{recursive:true,force:true})}
})
