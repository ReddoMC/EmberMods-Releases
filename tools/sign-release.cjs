const fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto'),{execFileSync}=require('node:child_process')
process.chdir(path.join(__dirname,'..'))
const dir=path.join(process.env.LOCALAPPDATA,'EmberModsPublisher')
const keyFile=path.join(dir,'update-key.dpapi'), pub='src/update-public.bin'
function protect(bytes,mode){
 const cmd=`Add-Type -AssemblyName System.Security; $data=[Convert]::FromBase64String([Console]::In.ReadToEnd()); [Convert]::ToBase64String([Security.Cryptography.ProtectedData]::${mode}($data,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser))`
 return Buffer.from(execFileSync('powershell.exe',['-NoProfile','-NonInteractive','-Command',cmd],{windowsHide:true,input:bytes.toString('base64')}).toString().trim(),'base64')
}
function raw(key){return Buffer.from(key.export({format:'jwk'}).x,'base64url')}
if(process.argv[2]==='init'){
 if(fs.existsSync(keyFile)||fs.existsSync(pub))throw Error('Refusing to overwrite an existing signing identity')
 fs.mkdirSync(dir,{recursive:true})
 const {privateKey,publicKey}=crypto.generateKeyPairSync('ed25519')
 fs.writeFileSync(keyFile,protect(privateKey.export({format:'der',type:'pkcs8'}),'Protect'),{flag:'wx'})
 fs.writeFileSync(pub,raw(publicKey),{flag:'wx'})
 console.log('Created a Windows user-protected signing key outside the source tree.')
}else{
 const version=fs.readFileSync('Cargo.toml','utf8').match(/^version\s*=\s*"(\d+\.\d+\.\d+)"/m)[1]
 const folder='builds/v'+version,installer=folder+'/EmberMods-Setup-'+version+'-x64.msi'
 const key=crypto.createPrivateKey({type:'pkcs8',format:'der',key:protect(fs.readFileSync(keyFile),'Unprotect')})
 if(!raw(crypto.createPublicKey(key)).equals(fs.readFileSync(pub)))throw Error('Wrong release key')
 const sha256=crypto.createHash('sha256').update(fs.readFileSync(installer)).digest('hex')
 const signature=crypto.sign(null,Buffer.from('EmberMods/windows-x64\n'+version+'\n'+sha256),key).toString('base64')
 fs.writeFileSync(folder+'/update.json',JSON.stringify({version,sha256,signature},null,2)+'\n')
 console.log('Signed '+installer)
}
