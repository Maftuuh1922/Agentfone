package dev.gawai.gps;
public class RouteTest {
 public static void main(String[] args){
  Route r=new Route(-6.2,106.8,-6.3,106.9,60,5);
  assert r.at(0)[0]==-6.2 && r.at(60)[0]==-6.3;
  assert Math.abs(r.at(30)[1]-106.85)<1e-8;
  assert Math.abs(new Route(0,179,0,-179,10,1).at(5)[1])==180;
  for(double[] a:new double[][]{{91,0,10,1},{0,181,10,1},{Double.NaN,0,10,1},{0,0,0,1},{0,0,10,-1},{0,0,10,Double.POSITIVE_INFINITY}}){
   try{new Route(a[0],a[1],0,0,a[2],a[3]);throw new AssertionError();}catch(IllegalArgumentException expected){}
  }
  System.out.println("Route endpoints, midpoint, date line, invalid inputs OK");
 }
}