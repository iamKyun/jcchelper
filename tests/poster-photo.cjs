'use strict';
const assert=require('node:assert/strict');
const {info,pixels,rectangle,load,regions}=require('../ui/poster-photo');
const png=(w,h)=>new Uint8Array([0x89,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,w>>>24,w>>>16,w>>>8,w,h>>>24,h>>>16,h>>>8,h]).buffer;
const jpeg=new Uint8Array([255,216,255,225,0,4,0,2,255,255,194,0,8,8,4,0,8,0,1,255,218]);
const bmp=new ArrayBuffer(26),b=new DataView(bmp);
b.setUint16(0,0x424d);b.setUint32(14,40,true);b.setUint32(18,156,true);b.setInt32(22,-222,true);
const webp=(tag,dims)=>{
  const raw=new Uint8Array(30);
  raw.set(Buffer.from('RIFF    WEBPVP8'+tag,'ascii'));raw.set(dims,20);
  return raw.buffer;
};
assert.equal(info(png(4000,3000)),'png');
const apng=new Uint8Array(56);
apng.set(new Uint8Array(png(100,100)));apng.set(Buffer.from('acTL'),37);
assert.throws(()=>info(apng.buffer));
apng.set(Buffer.from('IDAT'),37);apng.set(Buffer.from('acTL'),49);
assert.equal(info(apng.buffer),'png');
assert.equal(info(jpeg.buffer),'jpeg');
assert.equal(info(bmp),'bmp');
assert.equal(info(webp('X',[0,0,0,0,99,0,0,53,1,0])),'webp');
assert.equal(info(webp('L',[47,101,0,14,0])),'webp');
assert.equal(info(webp(' ',[0,0,0,0,0,0,15,2,33,1])),'webp');
const svg=Uint8Array.from(Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"/>')).buffer;
for(const invalid of [svg,new ArrayBuffer(0),png(0,5),png(10001,8),png(4000,3001),png(2**30,12),
  jpeg.buffer.slice(0,13),new Uint8Array([255,216,255,225,0,0]).buffer,
  webp('X',[2]),webp('X',[0,0,0,0,0,0,10,1,0,0]),webp('L',[47,255,255,255,255])]){
  assert.throws(()=>info(invalid),/图片|像素/);
}
const box=rectangle({x:.875,y:2},{x:-1,y:.25});
assert.deepEqual(box,{x:0,y:.25,w:.875,h:.75});
assert.deepEqual(pixels({naturalWidth:800,naturalHeight:360},box),[0,90,700,270]);
const reverse=rectangle({x:.75,y:.125},{x:.25,y:.75});
assert.deepEqual(pixels({naturalWidth:667,naturalHeight:399},reverse),[166,49,335,251]);
const image={naturalWidth:1200,naturalHeight:900};
const choices=[[10,0,740,400],[15,400,750,500]];
const panels=(boxes,size=[1200,900])=>regions(image,{regions:boxes,size});
const checked=panels(choices);
assert.deepEqual(checked,choices);
assert.notEqual(checked[0],choices[0]);
assert.throws(()=>panels(choices,[900,1200]),/手动框选/);
for(const invalid of [
  [],[choices[0]],[choices[0],choices[0]],...[
    [-1,410,700,400],[10,400,740,501],[10,400,1200,400],[0,400,119,64],
    [10,400,700.5,320],[10,399,740,410],[null,410,700,400],['10',410,700,400]
  ].map(b=>[choices[0],b])
])assert.throws(()=>panels(invalid),/手动框选/);
Promise.all([
  require('./poster-preview.cjs')(),
  assert.rejects(load({size:16777217,arrayBuffer:assert.fail}),/16 MB/),
  assert.rejects(load({size:svg.byteLength,type:'image/png',arrayBuffer:()=>svg}),/图片/)
]).then(()=>console.log('PASS • 攻略图格式、尺寸限制、反向框选与边界裁剪')).catch(e=>{console.error(e);process.exitCode=1;});
