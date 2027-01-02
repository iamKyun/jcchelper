'use strict';
// Exercise the import dialog with in-memory pictures and fake native replies.
// No file paths, browser clipboard, external model or roster store are used.
const assert=require('node:assert/strict');
const fs=require('node:fs'),vm=require('node:vm');
const db={set:23,version:'23.1',heroes:['甲','乙','丙'].map((name,i)=>({id:String(i+1),name,price:1,traits:[]})),items:[]};
const noop=()=>{},nodes=new Map(),calls=[],writes=[],crops=[];
const $=key=>{
  if(!nodes.has(key))nodes.set(key,{
    setAttribute:noop,scrollTo:noop,focus:noop,classList:{toggle:noop},removeAttribute:noop,
    querySelectorAll:()=>[],replaceChildren:noop,showModal(){this.open=true;},close(){this.open=false;}
  });
  return nodes.get(key);
};
const photo=require('../ui/poster-photo');
const ctx=vm.createContext({
  $,db,heroes:Object.fromEntries(db.heroes.map(h=>[h.id,h])),accent:[],esc:String,icon:()=>'',image:()=>'<img>',
  Actions:{set:noop},Formation:require('../ui/formation'),PosterDraft:require('../ui/poster-draft'),
  document:{addEventListener:noop},URL,Image:class {async decode(){}},ResizeObserver:class {observe(){}},
  Coach:{posterProfile:()=>({profileId:'a',model:'test',base:'https://example.invalid/'})},
  PosterPhoto:{...photo,load:()=> 'data:image/png;base64,ORIGINAL',
    cropRegion:(image,box)=>{crops.push(box);return 'data:image/png;base64,SINGLE';}},
  send:(command,value)=>calls.push({command,value}),showSavedRoster:noop,toast:noop,
  Roster:{savePoster:async draft=>{writes.push(draft);return 'saved';}}
});
const poster=vm.runInContext(fs.readFileSync(require.resolve('../ui/poster.js'),'utf8')+'\nPoster',ctx);
const answer=(request,result)=>poster.receive('posterResult',{set:db.set,version:db.version,request,result});
const tick=()=>new Promise(resolve=>setImmediate(resolve));
async function preview(){
  poster.init();
  Object.assign($('#posterImage'),{naturalWidth:900,naturalHeight:500});
  const file=$('#posterFile'),panel=$('#posterPreview'),save=$('#posterSave');
  file.files=[{}];file.onchange();await tick();
  const first=calls[0].value.request;
  assert.equal(calls[0].command,'readPoster');
  const boxes=[[0,0,410,220],[410,240,480,250]];
  answer(first,{size:[900,500],regions:boxes});
  assert.match(panel.innerHTML,/选择成型棋盘/);
  assert.ok(save.disabled&&$('#posterEdit').disabled);
  const choose=()=>panel.onclick({target:{closest:()=>({dataset:{posterRegion:'1'}})}});
  $('#posterAI').onclick();choose();await tick();
  assert.equal(calls.length,1);assert.equal(crops.length,0);
  $('#posterNo').onclick();choose();await tick();
  assert.deepEqual(crops,[boxes[1]]);
  assert.equal(calls[1].command,'readPoster');
  assert.equal(calls[1].value.image,'SINGLE');
  const partial={title:'阵容',boards:[{index:2,level:3,carry:null,slots:[['1',1,2,0,[]],['2',4,4,0,[]]]}],
    unconfirmed:[[2,1]]};
  answer(first,partial);
  assert.ok(save.disabled&&$('#posterEdit').disabled);
  answer(calls[1].value.request,partial);
  assert.match(panel.innerHTML,/posterHole/);
  assert.ok(save.disabled&&!$('#posterEdit').disabled);
  await save.onclick();assert.equal(writes.length,0);
  const check=()=>panel.onchange({target:{id:'posterReviewed',checked:true}});
  const pick=value=>panel.onchange({target:{dataset:{posterCorrect:'0'},value}});
  check();assert.ok(!save.disabled);
  pick('3');assert.ok(save.disabled);assert.doesNotMatch(panel.innerHTML,/posterHole/);
  pick('');assert.match(panel.innerHTML,/posterHole/);
  pick('3');check();
  $('#posterAI').onclick();$('#posterYes').onclick();
  assert.equal(calls[2].command,'readPosterAI');
  assert.equal(calls[2].value.image,'SINGLE');
  answer(calls[2].value.request,{...partial,regions:boxes,size:[900,500]});
  assert.match(panel.innerHTML,/posterHole/);
  assert.ok(save.disabled);
  $('#posterViewLocal').onclick();
  assert.ok(!save.disabled);
  await save.onclick();
  assert.equal(writes.length,1);
  assert.deepEqual(writes[0].boards[2].slots.at(-1),{id:'3',name:'丙',row:2,col:1,stars:0,items:[]});
  assert.equal($('#posterDialog').open,false);
}
module.exports=preview;
if(require.main===module)preview().then(()=>console.log('PASS • 一图流拼图分区、撤回补牌与本地和 AI 预览隔离'))
  .catch(error=>{console.error(error);process.exitCode=1;});
