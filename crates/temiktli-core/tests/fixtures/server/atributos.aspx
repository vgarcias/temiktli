<%@ Page Language="C#" AutoEventWireup="true" CodeBehind="Atributos.aspx.cs" Inherits="Sitio.Atributos" %>
<nav>
    <a class="x" href="<%= ResolveUrl("~/About.aspx") %>">Acerca de</a>
    <img src='<%# Eval("Url") %>' alt="Foto">
    <span class="b <%= C %>">Etiqueta</span>
</nav>
