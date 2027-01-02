'use strict';
// Offline only. A synthetic or independently annotated observation must supply
// both roles and measured geometry. This is not a combat or targeting model.
const {turn}=require('../ui/tempo');
const integer=(n,lo,hi)=>Number.isSafeInteger(n)&&n>=lo&&n<=hi;
const card=id=>typeof id==='string'&&/^[1-9]\d{0,9}$/.test(id);
const cell=p=>!!p&&integer(p.row,1,4)&&integer(p.col,1,7);
const key=p=>p.row*10+p.col;

// Two 4 x 7 boards share their front edge. Input row 1 is the front row
// on each side. The caller must measure both lateral orientation and which
// staggered rows are shifted right, counted from the farthest enemy row.
function geometry(oddRight){
  const cells=Array.from({length:56},(_,i)=>{
    const r=Math.floor(i/7),q=i%7-Math.floor((r+(oddRight?0:1))/2);
    return {q,r};
  });
  const distances=cells.map(a=>cells.map(b=>Math.max(Math.abs(a.q-b.q),
    Math.abs(a.r-b.r),Math.abs(a.q+a.r-b.q-b.r))));
  const edges=distances.map(row=>row.flatMap((d,i)=>d===1?[i]:[]));
  return {distances,edges};
}
const grids=[geometry(false),geometry(true)];

// Occupied cells may be endpoints but not intermediate steps. A missing
// path means no open route on the frozen board, not a failed attack.
function paths(grid,start,occupied){
  const queue=[start],steps=Array(56).fill(null);
  steps[start]=0;
  for(let i=0;i<queue.length;i++){
    const here=queue[i];
    for(const next of grid.edges[here]){
      if(steps[next]!=null)continue;
      steps[next]=steps[here]+1;
      if(!occupied.has(next))queue.push(next);
    }
  }
  return steps;
}

// A change of capture geometry or match invalidates all four annotations.
// Freshness and minimum time to act are explicit experiment inputs.
function recent(part,s){
  return part?.source==='observed'&&part.round===s.round&&part.session===s.session&&
    part.layout===s.layout&&integer(part.atMs,0,s.nowMs)&&s.nowMs-part.atMs<=s.maxAgeMs&&
    !part.obscured&&!part.roundHeld&&!part.manual&&!part.preview&&!part.replay&&!part.fromPaste&&
    !part.held&&!part.draft&&!part.combat&&!part.rolling&&!part.finished&&!part.seasonMismatch&&!part.lineupPage;
}

function board(team,enemy,s){
  if(!recent(team,s)||team.verified!==true||team.complete!==true||
    !Array.isArray(team.units)||!integer(team.count,1,12)||team.count!==team.units.length)return;
  const pieces=[],used=new Set(),ids=new Set();
  for(const p of team.units){
    if(!cell(p)||used.has(key(p))||!card(p.id)||ids.has(p.id)||p.verified!==true||p.obscured||
      !integer(p.star,1,3)||!Array.isArray(p.items)||p.items.length>3||![...p.items].every(card))return;
    used.add(key(p));ids.add(p.id);
    const row=enemy?4-p.row:3+p.row,col=enemy&&s.orientation.flip?7-p.col:p.col-1;
    pieces.push({id:p.id,row:p.row,col:p.col,star:p.star,items:[...p.items].sort(),
      enemy,at:row*7+col});
  }
  if(!ids.has(team.carry))return;
  return pieces.sort((a,b)=>a.at-b.at);
}

function validate(s){
  if(!s||turn(s.round)==null||!Number.isSafeInteger(s.session)||s.session<1||
    !Number.isSafeInteger(s.layout)||s.layout<1||!Number.isSafeInteger(s.nowMs)||
    !Number.isSafeInteger(s.maxAgeMs)||s.maxAgeMs<0||
    (s.source!==undefined&&s.source!=='observed'&&s.source!=='live')||
    s.phase!=='own-planning'||s.rolling!==false||s.pendingBuy!==false||s.shopComplete!==true||
    s.manual||s.preview||s.replay||s.fromPaste||s.draft||s.held||s.roundHeld||s.combat||s.scout||
    s.finished||s.obscured||s.seasonMismatch||s.lineupPage||s.choices?.length||s.pendingSwap||
    !integer(s.seconds,1,90)||!integer(s.requiredSeconds,1,s.seconds))return;
  const {pairing,orientation:o}=s;
  if(!recent(pairing,s)||!recent(o,s)||pairing.confirmed!==true||
    !integer(pairing.opponent,1,7)||s.enemy?.opponent!==pairing.opponent||o.opponent!==pairing.opponent||
    s.enemy.identityVerified!==true||o.measured!==true||s.own?.atMs<=s.enemy.atMs||
    pairing.atMs<s.enemy.atMs||o.atMs<s.enemy.atMs||
    typeof o.flip!=='boolean'||typeof o.oddRight!=='boolean')return;
  const own=board(s.own,false,s),enemy=board(s.enemy,true,s);
  if(!own||!enemy||!own.some(p=>p.id===s.mover)||!['approach','protect'].includes(s.goal)||
    !Array.isArray(s.guards)||![...s.guards].every(id=>id!==s.own.carry&&own.some(p=>p.id===id))||
    !Array.isArray(s.reserved)||![...s.reserved].every(cell))return;
  if((s.goal==='approach'&&s.mover===s.own.carry)||
    (s.goal==='protect'&&s.mover!==s.own.carry&&!s.guards.includes(s.mover)))return;
  const reserved=new Set(s.reserved.map(key)),guards=new Set(s.guards);
  const stamp=JSON.stringify([s.session,s.round,s.layout,pairing.opponent,o.flip,o.oddRight,
    s.goal,s.mover,s.own.carry,s.enemy.carry,[...guards].sort(),[...reserved].sort(),own,enemy]);
  const expires=Math.min(s.own.atMs,s.enemy.atMs,pairing.atMs,o.atMs)+s.maxAgeMs;
  return {own,enemy,reserved,guards,stamp,expires,grid:grids[Number(o.oddRight)]};
}

function measure(v,s,col){
  const {grid,enemy,guards}=v;
  const own=v.own.map(p=>p.id===s.mover?{...p,col,at:p.at+col-p.col}:p);
  const mover=own.find(p=>p.id===s.mover),carry=own.find(p=>p.id===s.own.carry);
  const target=enemy.find(p=>p.id===s.enemy.carry);
  const all=[...own,...enemy],occupied=new Set(all.map(p=>p.at));
  const from=grid.distances[mover.at],to=grid.distances[target.at];
  const direct=from[target.at],open=paths(grid,mover.at,occupied)[target.at];
  // These pieces overlap some shortest geometric line. They need not block
  // every one of those lines, so measure the actual free-cell detour too.
  const corridor=all.filter(p=>p!==mover&&p!==target&&from[p.at]+to[p.at]===direct)
    .map(p=>({side:p.enemy?'enemy':'own',id:p.id,row:p.row,col:p.col,distance:from[p.at]}))
    .sort((a,b)=>a.distance-b.distance);
  const back=paths(grid,carry.at,occupied),range=grid.distances[carry.at];
  const reachable=enemy.map(p=>back[p.at]).filter(d=>d!=null);
  const protection={
    adjacent:own.filter(p=>guards.has(p.id)&&range[p.at]===1).map(p=>p.id).sort(),
    nearest:Math.min(...enemy.map(p=>range[p.at])),
    open:reachable.length?Math.min(...reachable):null
  };
  return {row:mover.row,col,direct,open,corridor,protection};
}

function improves(a,b,goal){
  const p=a.protection,q=b.protection;
  if(!q.adjacent.every(id=>p.adjacent.includes(id))||p.nearest<q.nearest||
    (p.open??Infinity)<(q.open??Infinity))return false;
  if(goal==='approach')return a.open!=null&&a.open<(b.open??Infinity)&&a.direct<=b.direct;
  return p.adjacent.length>q.adjacent.length||p.nearest>q.nearest||
    p.open!=null&&q.open!=null&&p.open>q.open;
}

const stamps=new WeakMap();
function freeze(value){
  if(value&&typeof value==='object'){
    Object.values(value).forEach(freeze);
    Object.freeze(value);
  }
  return value;
}
function compare(s){
  const v=validate(s);
  if(!v)return null;
  const mover=v.own.find(p=>p.id===s.mover);
  const original=measure(v,s,mover.col),options=[];
  for(let col=1;col<=7;col++){
    // One drag on this row only. Consider both wings and immediate neighbors.
    if(col===4&&Math.abs(col-mover.col)>1)continue;
    if(v.own.some(p=>p.row===mover.row&&p.col===col)||v.reserved.has(key({row:mover.row,col})))continue;
    const option=measure(v,s,col);
    options.push({...option,improved:improves(option,original,s.goal)});
  }
  const better=options.filter(a=>a.improved);
  // Abstain if two alternatives trade advantages. Never rely on a guessed
  // retarget, break a known guard link, or turn an estimate into a hold.
  const pick=better.find(a=>better.every(b=>a===b||improves(a,b,s.goal)));
  const move=pick?{id:s.mover,from:{row:mover.row,col:mover.col},to:{row:pick.row,col:pick.col},
    reason:s.goal==='approach'?'静态棋盘通路估计从'+(original.open==null?'不通':original.open+'格')+'变为'+pick.open+'格':
      pick.protection.adjacent.length>original.protection.adjacent.length?'主力邻格增加一名保护者':'主力与最近对手的估算距离增加'}:null;
  const report=freeze({estimateOnly:true,original,options,move});
  stamps.set(report,{stamp:v.stamp,start:s.nowMs,expires:v.expires});
  return report;
}

function stillCurrent(report,s){
  const previous=stamps.get(report);
  if(!previous)return false;
  if(previous.stamp===validate(s)?.stamp&&s.nowMs>=previous.start&&s.nowMs<=previous.expires)return true;
  stamps.delete(report);
  return false;
}
module.exports={compare,stillCurrent};
