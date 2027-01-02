'use strict';
// Verify the Windows icon group, not just the WebView's copy of the artwork.
// The executable can contain the new UI and an older incremental resource.lib.
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');

function iconResources(exe){
  const pe=exe.readUInt32LE(0x3c);
  assert.equal(exe.readUInt32LE(pe),0x4550,'Expected a Windows executable');
  const section=pe+24+exe.readUInt16LE(pe+20);
  const count=exe.readUInt16LE(pe+6);
  for(let i=0;i<count;i++){
    const header=section+40*i;
    if(exe.toString('ascii',header,header+8)!=='.rsrc\0\0\0')continue;
    const base=exe.readUInt32LE(header+12),offset=exe.readUInt32LE(header+20);
    const data=exe.subarray(offset,offset+exe.readUInt32LE(header+16));
    // IMAGE_RESOURCE_DIRECTORY has a table of type, name, then language.
    const child=(dir,id)=>{
      const count=data.readUInt16LE(dir+12)+data.readUInt16LE(dir+14);
      for(let j=0;j<count;j++){
        const entry=dir+16+8*j;
        if(id===undefined||data.readUInt32LE(entry)===id)return data.readUInt32LE(entry+4)&0x7fffffff;
      }
      assert.fail('Missing icon resource '+id);
    };
    return (type,id)=>{
      const leaf=child(child(child(0,type),id));
      const pos=data.readUInt32LE(leaf)-base,size=data.readUInt32LE(leaf+4);
      assert.ok(pos>=0&&size>0&&pos+size<=data.length,'Invalid Windows icon data');
      return data.subarray(pos,pos+size);
    };
  }
  assert.fail('Missing Windows resource section');
}

const ico=fs.readFileSync(path.join(__dirname,'../src-tauri/icons/icon.ico'));
const exe=fs.readFileSync(process.argv[2]);
const resource=iconResources(exe);
// NSIS uses its first icon group. Tauri looks up WINDOWS_APP_ICON_RESOURCE_ID.
const installer=process.argv[3]==='--installer';
const group=resource(14,installer?undefined:32512);
const count=ico.readUInt16LE(4);
assert.ok(count>0&&group.subarray(0,6).equals(ico.subarray(0,6)),'Windows icon group differs');
for(let i=0;i<count;i++){
  const from=6+i*16,to=6+i*14;
  const size=ico.readUInt32LE(from+8),offset=ico.readUInt32LE(from+12);
  const image=resource(3,group.readUInt16LE(to+12));
  assert.ok(group.subarray(to,to+12).equals(ico.subarray(from,from+12))&&
    image.equals(ico.subarray(offset,offset+size)),'Stale Windows icon at '+(ico[from]||256)+' px');
}
console.log('Verified '+count+' embedded Windows icon sizes in '+(installer?'Setup':'the app'));

// The native coach and field are drawn from Rust include_bytes!, outside
// both the Windows icon group and the WebView. NSIS compresses its payload.
if(!installer){
  for(const name of ['corgi.png','actions.png','shop-crown.png','shop-gem.png']){
    const art=fs.readFileSync(path.join(__dirname,'../src-tauri/assets/overlay',name));
    assert.ok(art.length && exe.includes(art),'Missing or stale in-game artwork: '+name);
  }
  console.log('Verified embedded coach portrait and action sheet');
}
