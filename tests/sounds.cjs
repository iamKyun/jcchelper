'use strict';
// Route synthetic button clicks through the real action handlers. No WebView,
// audio device, player data or network requests are involved.
const assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
const clicks=new Set(),messages=[],previews=[],catalogRequests=[],elements=new Map(),storage=new Map();
const noop=()=>{};
function element(id){
  if(!elements.has(id))elements.set(id,{id,checked:false,dataset:{},classList:{toggle:noop,contains:()=>false},
    addEventListener:noop,setAttribute:noop,replaceChildren:noop,matches:()=>false,reset:noop,
    showPopover:noop,focus:noop,select:noop,options:[],getAttribute:()=>''});
  return elements.get(id);
}
const sample={id:'mine-test',set:19,title:'收藏测试',units:[['1','测试甲'],['2','测试乙']],
  carry:'1',stages:{},tasks:{},notes:{},changed:[]};
const data={set:19,heroes:[{id:'1',name:'测试甲',traits:[]},{id:'2',name:'测试乙',traits:[]}],items:[],
  comps:[{compId:'A',name:'主玩测试',gameCode:'test-code',heroes:[{heroId:'1'},{heroId:'2'}],conditions:[]}]};
let write,blocked=false;
const context=vm.createContext({
  document:{documentElement:{dataset:{}},querySelector:s=>element(s.slice(1)),querySelectorAll:()=>[],getElementById:element,
    addEventListener(name,fn){if(name==='click')clicks.add(fn);}},
  window:{addEventListener:noop,chrome:{webview:{addEventListener:noop,postMessage(msg){
    assert.notEqual(msg.type,'voice');
    if(msg.type==='voiceCatalog')catalogRequests.push({...msg});
    if(msg.type==='sound')messages.push(msg.cue);
    if(msg.type==='previewSound'||msg.type==='previewVoice')previews.push({...msg});
  }}}},
  localStorage:{getItem:key=>storage.get(key)??null,setItem(key,value){
    if(blocked)throw Error('Storage unavailable');
    storage.set(key,value);
  }},
  Engine:require('../ui/engine'),Formation:{...require('../ui/formation'),bindDrag:noop},setTimeout:fn=>fn(),
  Season:require('../ui/season'),Smeech:require('../ui/smeech'),Tempo:require('../ui/tempo'),data,noop,clearTimeout,
  RosterFile:{season:()=>({records:[sample]}),save:()=>{write=Promise.withResolvers();return write.promise;}},
  Guide:{open:noop,followTarget:noop,active:()=>false,suspend:noop},Journal:{paint:noop},
  Actions:{install:noop,set:noop,button:noop},Motion:{init:noop,reward:noop,navigate:noop,locked:cb=>cb(),cancelLock:noop,recognition:noop},
  LiveDesk:{init:noop,remember:noop,restore:noop,section:noop,hide:noop,sync:noop},
  Studio:{init:noop,receive:noop},Poster:{init:noop,receive:noop},Notebook:{init:noop,invalidate:noop},
  Timeline:{clear:noop,setVisible:noop,resized:noop,pinHint:noop}
});
const run=code=>vm.runInContext(code,context);
element('settingsPage').hidden=true;
for(const name of ['sounds','lineup','roster','mains','lock-offer','team-choice','scout','scout-cells','coach','library-sync','settings','app']){
  run(fs.readFileSync(require.resolve('../ui/'+name+'.js'),'utf8'));
}
run(`
  db=data;heroes=Object.fromEntries(db.heroes.map(h=>[h.id,h]));
  render=renderList=boardNow=toast=noop;
  Mains.read();Roster.load();
`);
const expect=(...cues)=>assert.deepEqual(messages.splice(0),cues);
async function click(dataset={},id='',disabled=false){
  const button={dataset,id,disabled,tagName:'BUTTON',closest:()=>null};
  const icon={closest:s=>((s==='[data-do]'&&dataset.do)||(s==='[data-coach]'&&dataset.coach))?button:null};
  const event={target:icon,composedPath:()=>[icon,button]};
  if(id&&!disabled)element(id).onclick?.(event);
  await Promise.all([...clicks].map(fn=>fn(event)));
}
function change(id,checked){
  const el=element(id);
  el.checked=checked;el.onchange({target:el});
  assert.equal(storage.get(id),checked?'yes':'no');
}
async function samples(prefix,cues,lines){
  const type=prefix==='voice'?'previewVoice':'previewSound';
  assert.ok(!element(prefix+'Preview').disabled);
  for(const [index,cue] of [...cues,cues[0]].entries()){
    await click({},prefix+'Preview');
    assert.deepEqual(previews.splice(0),[{type,cue}]);
    const caption=element(prefix+'Sample').textContent;
    const counter=(index%cues.length+1)+'/'+cues.length;
    if(lines)assert.equal(caption,'「'+lines[cue]+'」 · '+counter);
    else assert.ok(caption.endsWith(counter));
    expect();
  }
}
async function finishWrite(ok){
  write.resolve(ok);
  await new Promise(setImmediate); // Include the WebView handler's continuation.
}
function testPinnedLayout(){
  // A fresh WebView restores the saved layout once. Later sound/catalog
  // updates can reach the native HUD before its drag receipt reaches us.
  const file=fs.readFileSync(require.resolve('../ui/settings.js'),'utf8');
  const saved=new Map([['coachPosition','{"x":700,"y":2300}'],['coachDetailed','yes'],['hudEnabled','no']]);
  let failWrites=false;
  function startup(){
    const controls=new Map(),sent=[];
    const $=id=>{
      if(!controls.has(id))controls.set(id,{dataset:{},options:[],addEventListener:noop,
        getAttribute:noop,setAttribute:noop,defaultValue:'100',value:'100',get valueAsNumber(){return +this.value;}});
      return controls.get(id);
    };
    const settings=vm.runInNewContext(file+'\nSettings',{
      $, $$:()=>[],native:true,live:false,interval:0,toast:noop,document:{documentElement:{dataset:{}}},
      Timeline:{pinHint:noop},Motion:{init:noop},Coach:{markState:noop},
      Sounds:{init:noop,voiceState:enabled=>$('#speakTips').disabled=!enabled},
      localStorage:{getItem:key=>saved.get(key)??null,setItem(key,value){
        if(failWrites)throw Error('Storage unavailable');
        saved.set(key,value);
      }},
      send(type,data){assert.equal(type,'overlay');sent.push(structuredClone(data));}
    });
    settings.init();
    return {settings,$,sent};
  }
  const {settings,$,sent}=startup();
  settings.syncOverlay();
  assert.deepEqual(sent.shift(),{enabled:false,fast:true,cueSounds:false,speakTips:false,windowScale:100,
    position:{x:700,y:2300},detailed:true});
  function change(id,checked){$(id).checked=checked;$(id).onchange();}
  change('#hudEnabled',true);
  // No drag acknowledgement yet, so the stored position is stale.
  settings.syncOverlay();
  change('#cueSounds',true);
  change('#speakTips',true);
  assert.equal(sent.at(-1).speakTips,true);
  assert.equal(sent.at(-1).cueSounds,true);
  settings.coachPosition({x:65535,y:0});
  settings.coachDetailed(false);
  $('#coachScale').value='150';$('#coachScale').onchange();
  assert.equal(sent.at(-1).windowScale,150);
  $('#resetCoachScale').onclick();
  assert.equal(sent.at(-1).windowScale,100);
  change('#hudEnabled',false);change('#hudEnabled',true);
  assert.equal(sent.at(-1).enabled,true);
  failWrites=true;
  settings.coachPosition({x:100,y:200});
  settings.coachDetailed(true);
  settings.syncOverlay();
  failWrites=false;
  assert.equal(saved.get('coachPosition'),'{"x":65535,"y":0}');
  assert.equal(saved.get('coachDetailed'),'no');
  for(const msg of sent)assert.ok(!('position' in msg)&&!('detailed' in msg));
  const restart=startup();
  restart.settings.syncOverlay();
  assert.deepEqual(restart.sent[0].position,{x:65535,y:0});
  assert.equal(restart.sent[0].detailed,false);
  restart.settings.coachPosition(null); // Native right-click reset.
  assert.equal(saved.get('coachPosition'),'null');
  const reset=startup();
  reset.settings.syncOverlay();
  assert.equal(reset.sent[0].position,null);
  // A native update received during initialization also takes precedence.
  const early=startup();
  early.settings.coachPosition({x:100,y:200});
  early.settings.syncOverlay();
  assert.ok(!('position' in early.sent[0])&&early.sent[0].detailed===false);
  console.log('PASS • AI 置顶恢复、快速拖动回执、右键复位，语音和缩放保留当前布局');
}
async function test(){
  testPinnedLayout();
  const toggle=element('uiSounds'),cue=element('cueSounds'),voice=element('speakTips');
  const role=element('corgiVoice'),audition=element('voicePreview'),sampleLabel=element('voiceSample');
  const effects=['tap','switch','main','star','lock','release','nap','wake'];
  const scenes=['buy','deploy','restore','equip','position','hold','level','roll'];
  const catalog=ids=>run("receive({type:'voiceCatalog',data:"+JSON.stringify(ids)+"})");
  assert.deepEqual(catalogRequests,[{type:'voiceCatalog'}]);
  assert.ok(!toggle.checked&&!cue.checked&&!voice.checked&&!role.checked);
  assert.ok(voice.disabled&&audition.disabled);
  for(const ids of [[],['unknown','saluteVoice',{},null],null]){
    catalog(ids);
    assert.ok(voice.disabled&&audition.disabled&&!cue.disabled);
    assert.equal(element('gameVoiceState').textContent,'待收录');
    assert.ok(element('voiceHint').textContent.includes('待收录'));
    await click({},'voicePreview');
    assert.equal(sampleLabel.textContent,'');
    assert.deepEqual(previews,[]);
  }
  catalog(['hold','deploy','deploy','unknown',null]);
  assert.ok(!voice.disabled&&!audition.disabled&&!voice.checked);
  assert.equal(element('gameVoiceState').textContent,'');
  await samples('voice',['deploy','hold']);
  assert.equal(sampleLabel.textContent,'「该上场啦！」 · 1/2');
  catalog(['deploy','hold']);
  await click({},'voicePreview');
  assert.deepEqual(previews.splice(0),[{type:'previewVoice',cue:'hold'}]);
  assert.equal(sampleLabel.textContent,'「先别刷了。」 · 2/2');
  catalog([]);
  await click({},'voicePreview');
  assert.ok(voice.disabled&&audition.disabled&&!sampleLabel.textContent&&!previews.length);
  catalog(scenes);
  await click();run("Sounds.play('lock')");expect();
  await samples('uiSound',effects);
  await click({},'corgiVoicePreview');
  assert.deepEqual(previews.splice(0),[{type:'previewSound',cue:'saluteVoice'}]);
  assert.ok(!toggle.checked&&!role.checked);
  change('corgiVoice',true);
  run('Sounds.locked()');expect('saluteVoice');
  change('cueSounds',true);change('speakTips',true);change('hudEnabled',false);
  assert.ok(cue.disabled&&cue.checked&&voice.disabled&&!toggle.disabled&&!role.disabled);
  await samples('cueSound',scenes);
  await samples('voice',scenes,{
    buy:'来牌啦！',hold:'先别刷了。',deploy:'该上场啦！',restore:'换回来吧。',
    equip:'记得给装备。',position:'调一下站位。',level:'可以升人口了。',roll:'可以搜牌了。'
  });
  assert.ok(!toggle.checked&&voice.checked&&cue.checked);
  change('uiSounds',true);
  run('Settings.init()');
  assert.ok(toggle.checked&&voice.checked&&voice.disabled&&cue.checked&&cue.disabled&&role.checked);
  await click({coach:'lock',id:'A'});expect('salute');
  await click({coach:'lock',id:'A'});expect('release');
  run('const syncLock=Motion.locked;let decoded;Motion.locked=cb=>decoded=cb;Sounds.locked()');
  change('corgiVoice',false);
  run('decoded();Motion.locked=syncLock');expect();
  change('hudEnabled',true);
  assert.ok(!cue.disabled&&cue.checked&&!voice.disabled&&voice.checked);
  change('cueSounds',false);
  assert.ok(!cue.disabled&&!cue.checked&&voice.checked);
  await samples('uiSound',effects);
  await click();expect('tap');
  await click({},'',true);
  for(const id of ['uiSounds','cueSounds','speakTips','rosterSave','rosterApply','lineupApply'])await click({},id);
  await click({pref:'speakTips'});await click({pref:'cueSounds'});run("Sounds.play('unknown')");expect();
  await click({do:'tab',id:'review'});expect('switch');
  await click({do:'tab',id:'review'});expect();
  await click({do:'tab',id:'live'});expect('switch');
  const main={do:'mainToggle',id:'A'},fixed={do:'mainFix',id:'A'};
  blocked=true;await click(main);expect();
  blocked=false;await click(main);expect('main');
  await click(fixed);expect('lock');await click(fixed);expect('release');
  await click(main);expect('release');
  const star={do:'starRoster',id:sample.id};
  await click(star);expect();
  await finishWrite(true);expect('star');
  await click(star);await finishWrite(true);expect('release');
  await click(star);await finishWrite(false);expect();
  await click(star);toggle.checked=false;await finishWrite(true);expect();toggle.checked=true;
  await click({do:'playComp',id:'A'});expect(); // No live match.
  await click({coach:'lock',id:'missing'});expect();
  await click({coach:'lock',id:'A'});expect('lock');
  await click({coach:'lock',id:'A'});expect('release');
  await click({do:'importCode'});await new Promise(setImmediate);expect('tap');
  await run("Lineup.open('test-code')");expect('lock');
  run("Coach.select('A',true)");expect();
  await click({do:'useRoster',id:sample.id});expect('lock');
  run('Mains.read();Roster.load();Lineup.release()');expect();
  toggle.checked=false;await click(main);await click();expect();
  console.log('PASS • 独立音效与语音开关、试听轮换、点击去重、主玩、收藏写入、切页与锁阵');
}
test().catch(error=>{console.error(error);process.exitCode=1;});
