const fs=require('fs'),crypto=require('crypto'),assert=require('node:assert/strict')
const folder=process.argv[2]
const {version,sha256,signature}=JSON.parse(fs.readFileSync(folder+'/update.json'))
const publicKey=crypto.createPublicKey({format:'jwk',key:{kty:'OKP',crv:'Ed25519',x:fs.readFileSync('src/update-public.bin').toString('base64url')}})
assert(crypto.verify(null,Buffer.from('EmberMods/windows-x64\n'+version+'\n'+sha256),publicKey,Buffer.from(signature,'base64')))
assert.equal(crypto.createHash('sha256').update(fs.readFileSync(folder+'/EmberMods-Setup-'+version+'-x64.msi')).digest('hex'),sha256)
console.log('Verified installer and release signature',version)
