package dev.gawai.gps;
final class Route {
 final double lat,lon,endLat,endLon,seconds,accuracy;
 Route(double a,double b,double c,double d,double t,double m){
  if(!(Math.abs(a)<=90 && Math.abs(c)<=90 && Math.abs(b)<=180 && Math.abs(d)<=180 && t>=1 && t<=3600 && m>=0.1 && m<=10000)) throw new IllegalArgumentException();
  lat=a; lon=b; endLat=c; endLon=d; seconds=t; accuracy=m;
 }
 double[] at(double s){
  if(s<=0)return new double[]{lat,lon};
  if(s>=seconds)return new double[]{endLat,endLon};
  double f=s/seconds; double x=lon+((endLon-lon+540)%360-180)*f;
  return new double[]{lat+(endLat-lat)*f, x>180?x-360:x< -180?x+360:x};
 }
}