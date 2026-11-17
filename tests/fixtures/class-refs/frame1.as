import p1.p2.QImp;
import p1.p2.QImpUsed;
trace("start");
trace(SStatic.hello());
trace(SProp.v);
var f = SValue; trace(typeof f);
var o = new Object(); trace(o instanceof SInst);
var n = new SNew(); trace(n.k);
var t:SType; trace("type " + t);
function g():Void { var SLocal = 3; trace(SLocal); }
g();
trace(o.SMember);
trace(SCast(o));
var b:p1.p2.QType; trace("q " + b);
function h(x:p1.p2.QParam):p1.p2.QRet { return null; }
trace(h(null));
trace(p1.p2.QCall.hello());
trace(QImpUsed.v);
function sm() { var SScope = 1; return SScope; }
trace(sm());
trace(SScope.v);
function sk(SScope2) { return SScope2; }
trace(sk(2));
trace(SScope2.v);
function sp(SParam) { return SParam; }
trace(sp(3));
trace("end");
