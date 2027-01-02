'use strict';

// The search index mixes factual records with playbooks. Only actionable
// strategies have a personal editor. New data types are read-only by default.
const SeasonBook=(()=>{
  const guideSource='DataTFT 攻略';
  const fields=[['core','核心思路'],['open','开局条件'],['early','前期'],['mid','中期'],['late','后期']];
  const sections=[
    [guideSource,guideSource,'套'],
    ['阵容运营','阵容运营','套','routeList'],['教练策略','教练策略','条','strategyList'],
    ['弈子','弈子与解锁','名'],['羁绊机制','羁绊','种'],['装备','装备','件'],['强化','强化符文','个'],
    ['赛季机制','赛季机制','条'],['条件补充','条件补充','条'],
    ['DataTFT','阵容与统计','套'],['过渡样本','过渡样本','组'],['本地推算','过渡与留牌','条'],
    ['社区攻略','社区攻略','条'],['运营参考','运营参考','条']
  ];
  const byKind=new Map(sections.map(row=>[row[0],row]));
  const canEdit=source=>['阵容运营','教练策略','运营参考','社区攻略','本地推算'].includes(source);
  const caption=k=>{
    const suffix=' · '+k.source;
    return k.title.endsWith(suffix)?k.title.slice(0,-suffix.length):k.title;
  };
  function groups(rows,counts=null){
    const buckets=new Map();
    for(const row of rows){
      if(!byKind.has(row.source))continue;
      if(!buckets.has(row.source))buckets.set(row.source,[]);
      buckets.get(row.source).push(row);
    }
    // Keep the first (most relevant) search hit at the top.
    const order=counts?sections:Array.from(buckets.keys(),k=>byKind.get(k));
    return order.map(([kind,name,unit,style=''])=>{
      const items=buckets.get(kind)||[];
      return {kind,name,unit,style,items,count:counts?.[kind]??items.length};
    }).filter(s=>s.count>0);
  }
  function key(source,id,title,url,version){
    if(!canEdit(source))return '';
    if(source==='运营参考'&&url)return JSON.stringify([source,url,id]);
    return JSON.stringify([source,version,id,title]);
  }
  // The library owns identity and version. An imported or saved copy may
  // have the same title or even carry extra fields copied from a guide.
  function published(db,c){
    return db?.provider==='datatft'&&String(db.version).startsWith(db.set+'.')&&
      c?.kind==='guide'&&!c.archive&&!c.imported&&!!db.comps?.includes(c);
  }
  function verifiedNotes(c){
    if(!c||c.strategyRosterConflict||!/^[0-9a-f]{64}$/.test(c.strategyKey||''))return null;
    const notes=c.strategyGuide;
    return fields.some(([key])=>typeof notes?.[key]==='string'&&notes[key].trim())?notes:null;
  }
  function guide(db,c){
    return published(db,c)?verifiedNotes(c):null;
  }
  function coverage(db,c){
    if(!published(db,c))return null;
    const notes=verifiedNotes(c);
    const missing=fields.filter(([key])=>typeof notes?.[key]!=='string'||!notes[key].trim()).map(([,name])=>name);
    return {present:!!notes,missing,conflict:c.strategyRosterConflict===true};
  }
  function coverageLabel(db){
    const list=(db?.comps||[]).map(c=>coverage(db,c)).filter(Boolean);
    if(!list.length)return '';
    const ready=list.filter(c=>c.present),partial=ready.filter(c=>c.missing.length).length;
    return '运营攻略 '+ready.length+' / '+list.length+' 套'+(partial?'，其中 '+partial+' 套仅有部分段落':'');
  }
  function validSync(sync){
    return sync===undefined||!!sync&&typeof sync==='object'&&!Array.isArray(sync)&&
      Object.entries(sync).every(([k,v])=>['checked','failed','source','detail'].includes(k)&&
        Number.isSafeInteger(v)&&v>=0);
  }
  function guidePatch(db,c,next){
    if(!published(db,c)||c.strategyRosterConflict||!next||c.compId!==next.compId||c.name!==next.name||
       c.gameCode!==next.gameCode||c.kind!==next.kind||next.archive||next.imported||next.strategyRosterConflict||
       !Array.isArray(next.heroes)||!Array.isArray(c.heroes)||c.heroes.length!==next.heroes.length||
       c.heroes.some((h,i)=>!next.heroes[i]||h.heroId!==next.heroes[i].heroId||h.isCarry!==next.heroes[i].isCarry)||
       c.strategyKey&&c.strategyKey!==next.strategyKey||!verifiedNotes(next))return false;
    // A delayed response must not erase a previously displayed paragraph.
    const old=guide(db,c);
    if(fields.some(([key])=>old?.[key]&&(typeof next.strategyGuide[key]!=='string'||!next.strategyGuide[key].trim())))return false;
    const last=c.strategySync?.detail;
    if(last&&!(next.strategySync?.detail>=last))return false;
    const {strategyGuide,strategySync,strategyKey}=next;
    if(Array.isArray(strategyGuide)||Object.entries(strategyGuide).some(([k,v])=>
      !fields.some(([name])=>name===k)||typeof v!=='string'))return false;
    if(!validSync(strategySync))return false;
    return {strategyGuide,strategySync,strategyKey};
  }
  function applyGuide(db,c,next){
    const patch=guidePatch(db,c,next);
    if(!patch)return false;
    Object.assign(c,patch);
    return true;
  }
  function equalValue(a,b){
    if(a===b)return true;
    if(!a||!b||typeof a!=='object'||typeof b!=='object'||Array.isArray(a)!==Array.isArray(b))return false;
    const keys=Object.keys(a);
    return keys.length===Object.keys(b).length&&keys.every(k=>Object.hasOwn(b,k)&&equalValue(a[k],b[k]));
  }
  function onlyChanges(c,next,patch){
    for(const key of new Set([...Object.keys(c),...Object.keys(next)])){
      if(Object.hasOwn(patch,key))continue;
      if(!Object.hasOwn(c,key)||!Object.hasOwn(next,key)||!equalValue(c[key],next[key]))return false;
    }
    return true;
  }
  function applyDiagram(db,c,next){
    // A manual formation read adds positions, an opening example and the
    // usual augments. Keep measured stages and all other roster data intact.
    if(!published(db,c)||!Array.isArray(c.heroes)||!Array.isArray(next?.heroes)||!c.heroes.length||next.heroes.length!==c.heroes.length||
      !next.diagram||next.diagram.lead!==c.heroes.find(h=>h.isCarry)?.heroId||!Array.isArray(next.opening)||!Array.isArray(next.augments)||
      c.heroes.some(h=>h.position)||new Set(next.heroes.map(h=>h?.position)).size!==c.heroes.length||
      next.heroes.some((h,i)=>!h||typeof h.position!=='string'||!/^[1-4],[1-7]$/.test(h.position)||
        !onlyChanges(c.heroes[i],h,{position:true})))return false;
    const patch={heroes:next.heroes,opening:next.opening,augments:next.augments,diagram:next.diagram};
    if(next.strategyGuide){
      const notes=guidePatch(db,c,next);
      if(!notes)return false;
      Object.assign(patch,notes);
    }else if(!c.strategyGuide){
      // A verified diagram may have no guide prose. Cache metadata remains
      // optional and must not turn the empty entry into a readable guide.
      if(c.strategyKey&&c.strategyKey!==next.strategyKey||next.strategyKey!==undefined&&!/^[0-9a-f]{64}$/.test(next.strategyKey)||
        !validSync(next.strategySync)||(c.strategySync?.detail||0)>(next.strategySync?.detail||0))return false;
      if(next.strategyKey)patch.strategyKey=next.strategyKey;
      if(next.strategySync)patch.strategySync=next.strategySync;
    }
    if(!onlyChanges(c,next,patch))return false;
    Object.assign(c,patch);
    return true;
  }
  function applyGuides(db,changes){
    if(!Array.isArray(db?.comps)||!Array.isArray(changes)||!changes.length||changes.length>db.comps.length)return null;
    // Validate the entire batch before touching any shared roster. These
    // objects are also held by the editor, the board and the live coach.
    const patches=new Map();
    for(const next of changes){
      if(!next||typeof next.compId!=='string'||!next.compId)return null;
      const matches=db.comps.filter(c=>c.compId===next.compId);
      if(matches.length!==1)return null;
      const c=matches[0],patch=guidePatch(db,c,next);
      if(!patch||patches.has(c)||equalValue(c.strategyGuide,next.strategyGuide))return null;
      if(!onlyChanges(c,next,patch))return null;
      patches.set(c,patch);
    }
    for(const [c,patch] of patches)Object.assign(c,patch);
    return [...patches.keys()];
  }
  function paragraphs(body){
    const notes={};
    for(const line of String(body||'').split('\n')){
      const field=fields.find(([,label])=>line.startsWith(label+'　'));
      if(field)notes[field[0]]=line.slice(field[1].length+1);
    }
    return notes;
  }
  const validRound=round=>typeof round==='string'&&/^(?:10|[1-9])-[1-7]$/.test(round);
  function mentionsRound(text,round){
    return !!text&&validRound(round)&&new RegExp('(?:^|[^0-9-])'+round+'(?![0-9-])').test(text);
  }
  function guidePhase(round,notes){
    if(!validRound(round))return '';
    const n=Number(round.split('-')[0]);
    const phase=n<=2?'early':n===3?'mid':'late';
    // Match the native planner. A clear round in the adjacent earlier
    // chapter wins only if the current one exists and lacks that cue.
    if(phase==='early'||!notes?.[phase]||mentionsRound(notes[phase],round))return phase;
    const previous=phase==='mid'?'early':'mid';
    return mentionsRound(notes[previous],round)?previous:phase;
  }
  function guideCredit(db,c,round,receipt){
    if(!receipt||receipt.id!==c?.compId||receipt.round!==round||receipt.version!==db.version)return '';
    const notes=guide(db,c),phase=guidePhase(round,notes);
    const label=fields.find(([key])=>key===phase)?.[1];
    return notes?.[phase]&&label&&label===receipt.phase?'已读 DataTFT '+label+'攻略':'';
  }
  function guideHTML(notes,escape,phase=''){
    if(!notes)return '';
    const rows=fields.flatMap(([key,label])=>{
      const text=typeof notes[key]==='string'?notes[key].trim():'';
      if(!text)return [];
      const stage=key==='early'||key==='mid'||key==='late';
      const current=stage&&key===phase?' aria-current="step"':'';
      return ['<div class="'+(stage?'guidePhase':'guidePoint')+'" data-guide-part="'+key+'"'+current+'><dt>'+label+
        '</dt><dd>'+escape(text)+'</dd></div>'];
    });
    return rows.length?'<dl class="guideNotes">'+rows.join('')+'</dl>':'';
  }
  return {groups,canEdit,caption,key,guideSource,guide,coverage,coverageLabel,applyGuide,applyGuides,applyDiagram,paragraphs,guidePhase,mentionsRound,guideCredit,guideHTML};
})();
if(typeof module!=='undefined')module.exports=SeasonBook;
