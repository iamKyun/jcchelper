'use strict';
// Only user-selected image bytes enter this module. No clipboard polling,
// remote URLs, filenames, paths or persistent browser storage.
const PosterPhoto=(()=>{
  const limit=16*1024*1024;
  const bad='请使用清晰的 PNG、JPG、WebP 或 BMP 图片';
  function info(buffer){
    const view=new DataView(buffer);
    const u8=i=>view.getUint8(i),u16=(i,le=false)=>view.getUint16(i,le),u32=(i,le=false)=>view.getUint32(i,le);
    let kind,w,h;
    try{
      if(u32(0)===0x89504e47&&u32(4)===0x0d0a1a0a&&u32(12)===0x49484452){
        kind='png';w=u32(16);h=u32(20);
        // A moving preview could show a different frame when cropped or sent.
        for(let i=8;i+12<=view.byteLength;i+=12+u32(i)){
          const chunk=u32(i+4);
          if(chunk===0x6163544c)throw new Error(bad); // acTL
          if(chunk===0x49444154||chunk===0x49454e44)break;
        }
      }else if(u16(0)===0xffd8){
        kind='jpeg';
        // SOF, before the first compressed scan. Segment lengths include their own two bytes.
        for(let i=2;i<view.byteLength&&u8(i)===255;){
          while(u8(i)===255)i++;
          const tag=u8(i++);
          if(tag===0xda||tag===0xd9)break;
          if(tag===1||tag>=0xd0&&tag<=0xd7)continue;
          const length=u16(i);
          if(length<2||i+length>view.byteLength)break;
          if(tag>=0xc0&&tag<=0xcf&&![0xc4,0xc8,0xcc].includes(tag)){
            h=u16(i+3);w=u16(i+5);break;
          }
          i+=length;
        }
      }else if(u32(0)===0x52494646&&u32(8)===0x57454250){
        kind='webp';
        const chunk=u32(12);
        if(chunk===0x56503858){
          if(u8(20)&2)throw new Error(bad);
          w=(u32(23,true)>>>8)+1;h=(u32(26,true)>>>8)+1;
        }else if(chunk===0x5650384c&&u8(20)===47){
          w=(u32(21,true)&16383)+1;h=((u32(21,true)>>>14)&16383)+1;
        }else if(chunk===0x56503820){
          w=u16(26,true)&16383;h=u16(28,true)&16383;
        }
      }else if(u16(0)===0x424d&&u32(14,true)>=40){
        kind='bmp';w=u32(18,true);h=Math.abs(view.getInt32(22,true));
      }
    }catch{throw new Error(bad);}
    if(!w||!h)throw new Error(bad);
    if(Math.max(w,h)>10000||w*h>12000000)throw new Error('单边最多 10000 像素，总计最多 1200 万像素，请先裁剪图片');
    return kind;
  }
  function url(blob){
    return new Promise((resolve,reject)=>{
      const reader=new FileReader();
      reader.onerror=()=>reject(new Error('无法读取图片，请重新选择'));
      reader.onload=()=>resolve(reader.result);
      reader.readAsDataURL(blob);
    });
  }
  async function raster(source,x,y,w,h){
    const canvas=document.createElement('canvas');
    canvas.width=w;canvas.height=h;
    const ctx=canvas.getContext('2d',{alpha:false});
    ctx.fillStyle='white';ctx.fillRect(0,0,w,h);
    ctx.drawImage(source,x,y,w,h,0,0,w,h);
    const encode=type=>new Promise(resolve=>canvas.toBlob(resolve,type,0.95));
    let b=await encode('image/png');
    if(!b||b.size>limit)b=await encode('image/jpeg');
    canvas.width=canvas.height=1;
    if(!b||b.size>limit)throw new Error('选区过大，请缩小范围后再试');
    return url(b);
  }
  async function load(file){
    if(!file?.size||file.size>limit)throw new Error('请选择 16 MB 以内的攻略图');
    const bytes=await file.arrayBuffer();
    const type=info(bytes),blob=new Blob([bytes],{type:'image/'+type});
    // Preserve the original pixels for local matching. The native side always
    // re-encodes the selected pixels before an explicitly confirmed AI call.
    if(type==='png'||type==='jpeg')return url(blob);
    const bitmap=await createImageBitmap(blob).catch(()=>null);
    if(!bitmap)throw new Error(bad);
    try{return await raster(bitmap,0,0,bitmap.width,bitmap.height);}
    finally{bitmap.close();}
  }
  // Store selection in fractions of the actual rendered image, never of the
  // letterboxed viewport. Keep it valid after resize and reverse drags.
  function rectangle(start,end){
    const clamp=n=>Math.max(0,Math.min(1,n));
    const x=clamp(Math.min(start.x,end.x)),y=clamp(Math.min(start.y,end.y));
    return {x,y,w:clamp(Math.max(start.x,end.x))-x,h:clamp(Math.max(start.y,end.y))-y};
  }
  function pixels(img,rect){
    const w=img.naturalWidth,h=img.naturalHeight;
    const x=Math.floor(w*rect.x),y=Math.floor(h*rect.y);
    return [x,y,Math.min(w,Math.ceil(w*(rect.x+rect.w)))-x,Math.min(h,Math.ceil(h*(rect.y+rect.h)))-y];
  }
  // Native proposals refer to the decoded, oriented pixels. Do not scale a
  // stale result to another picture, or offer alternate fits of one board.
  function regions(img,data){
    const {naturalWidth:w,naturalHeight:h}=img,boxes=data?.regions,size=data?.size;
    const error='棋盘范围无法核对，请手动框选一张完整棋盘';
    if(!Array.isArray(size)||size.length!==2||size[0]!==w||size[1]!==h||
      !Array.isArray(boxes)||boxes.length<2||boxes.length>12)throw new Error(error);
    const out=[];
    for(const box of boxes){
      if(!Array.isArray(box)||box.length!==4||!Array.from(box).every(Number.isSafeInteger))throw new Error(error);
      const [x,y,width,height]=box;
      if(x<0||y<0||width<120||height<64||x+width>w||y+height>h||
        out.some(([a,b,u,v])=>x<a+u&&a<x+width&&y<b+v&&b<y+height))throw new Error(error);
      out.push([...box]);
    }
    return out;
  }
  return {load,info,rectangle,pixels,regions,crop:(img,rect)=>raster(img,...pixels(img,rect)),
    cropRegion:(img,box)=>raster(img,...box)};
})();
if(typeof module==='object')module.exports=PosterPhoto;
