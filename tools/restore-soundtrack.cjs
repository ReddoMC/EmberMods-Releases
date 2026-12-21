// Recover the bundled MP3 from the project's signed v0.6.4 application.
// This restores the original media bytes; it does not fetch a replacement song.
const fs=require('node:fs'),crypto=require('node:crypto')
const executable=fs.readFileSync(process.argv[2])
let recovered
for(let start=executable.indexOf('ID3');start>=0;start=executable.indexOf('ID3',start+3)){
 const tag=executable.subarray(start,start+10)
 if(tag.length!==10||![2,3,4].includes(tag[3])||[...tag.subarray(6)].some(x=>x>=128))continue
 const length=[...tag.subarray(6)].reduce((n,x)=>n*128+x,0)
 let end=start+10+length,frames=0
 while(end+4<=executable.length){
  const h=executable.readUInt32BE(end),version=h>>>19&3,layer=h>>>17&3,rate=h>>>10&3,index=h>>>12&15
  if(h>>>21!==0x7ff||version===1||layer!==1||rate===3||index===0||index===15)break
  const bitrates=version===3?[0,32,40,48,56,64,80,96,112,128,160,192,224,256,320]:[0,8,16,24,32,40,48,56,64,80,96,112,128,144,160]
  const sample=[44100,48000,32000][rate]/(version===3?1:version===2?2:4)
  const size=Math.floor((version===3?144:72)*bitrates[index]*1000/sample)+(h>>>9&1)
  if(end+size>executable.length)break
  end+=size;frames++
 }
 if(frames<1000)continue
 if(executable.toString('ascii',end,end+3)==='TAG'&&end+128<=executable.length)end+=128
 if(recovered)throw Error('More than one soundtrack candidate')
 recovered=Buffer.from(executable.subarray(start,end))
}
if(!recovered)throw Error('Original soundtrack was not found')
const digest=crypto.createHash('sha256').update(recovered).digest('hex')
if(process.argv[4]&&digest!==process.argv[4])throw Error('Recovered soundtrack checksum mismatch')
fs.writeFileSync(process.argv[3],recovered,{flag:'wx'})
console.log('Recovered original MP3:',recovered.length,'bytes; SHA256:',digest)
